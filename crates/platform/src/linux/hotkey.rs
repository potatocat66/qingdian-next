//! Linux X11 全局热键（XGrabKey）与 Wayland/uinput 能力探测。

#![cfg(target_os = "linux")]

use crate::InputBackend;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

const SHIFT_MASK: u16 = 0x0001;
const CONTROL_MASK: u16 = 0x0004;
const MOD1_MASK: u16 = 0x0008; // Alt

/// Linux 热键事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinuxHotkeyEvent {
    pub virtual_key: u32,
    pub modifiers: u32,
}

enum Command {
    Register {
        virtual_key: u32,
        modifiers: u32,
        reply: Sender<Result<(), String>>,
    },
    Stop,
}

/// X11 全局热键管理器（独立连接 + 轮询事件）。
pub struct LinuxHotkeyManager {
    commands: Mutex2<Sender<Command>>,
    events: Receiver<LinuxHotkeyEvent>,
    handle: Option<JoinHandle<()>>,
}

/// 为便于 Drop 中发送命令，Sender 用简单包装避免语义混乱。
type Mutex2<T> = T;

impl LinuxHotkeyManager {
    pub fn new() -> Result<Self, String> {
        let (connection, screen_number) =
            RustConnection::connect(None).map_err(|error| format!("连接 X11 失败：{}", error))?;
        let root = connection.setup().roots[screen_number].root;
        let keycodes = load_keycodes(&connection)?;

        let (command_sender, command_receiver) = channel::<Command>();
        let (event_sender, event_receiver) = channel::<LinuxHotkeyEvent>();
        let (ready_sender, ready_receiver) = channel::<()>();

        let handle = thread::Builder::new()
            .name("qingdian-x11-hotkeys".into())
            .spawn(move || {
                let mut grabbed: Vec<(u8, u16)> = Vec::new();
                let mut map: HashMap<String, u32> = HashMap::new();
                for (keysym, keycode) in &keycodes {
                    map.insert(keysym.to_string(), *keycode as u32);
                }
                let _ = ready_sender.send(());

                loop {
                    // 处理注册/停止命令
                    loop {
                        match command_receiver.try_recv() {
                            Ok(Command::Register {
                                virtual_key,
                                modifiers,
                                reply,
                            }) => {
                                let result = grab_key(
                                    &connection,
                                    root,
                                    &keycodes,
                                    virtual_key,
                                    modifiers,
                                    &mut grabbed,
                                );
                                let _ = reply.send(result);
                            }
                            Ok(Command::Stop) => return,
                            Err(TryRecvError::Disconnected) => return,
                            Err(TryRecvError::Empty) => break,
                        }
                    }

                    while let Some(event) = connection.poll_for_event().ok().flatten() {
                        if let Event::KeyPress(key) = event {
                            let modifiers = state_to_modifiers(u16::from(key.state));
                            if let Some(virtual_key) = keycode_to_vk(&keycodes, key.detail) {
                                let _ = event_sender.send(LinuxHotkeyEvent {
                                    virtual_key,
                                    modifiers,
                                });
                            }
                        }
                    }

                    connection.flush().ok();
                    thread::sleep(Duration::from_millis(20));
                }
            })
            .map_err(|error| format!("创建热键线程失败：{}", error))?;

        ready_receiver
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "热键线程启动超时".to_string())?;

        Ok(Self {
            commands: command_sender,
            events: event_receiver,
            handle: Some(handle),
        })
    }

    /// 注册热键；modifiers 使用 1=Alt 2=Ctrl 4=Shift。
    pub fn register(&self, virtual_key: u32, modifiers: u32) -> Result<(), String> {
        let (reply_sender, reply_receiver) = channel();
        self.commands
            .send(Command::Register {
                virtual_key,
                modifiers,
                reply: reply_sender,
            })
            .map_err(|_| "热键线程已退出".to_string())?;
        reply_receiver
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "热键注册超时".to_string())?
    }

    /// 非阻塞取一个事件。
    pub fn try_recv(&self) -> Option<LinuxHotkeyEvent> {
        self.events.try_recv().ok()
    }
}

impl Drop for LinuxHotkeyManager {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn grab_key(
    connection: &RustConnection,
    root: Window,
    keycodes: &HashMap<u32, u8>,
    virtual_key: u32,
    modifiers: u32,
    grabbed: &mut Vec<(u8, u16)>,
) -> Result<(), String> {
    let keysym = crate::linux::vk_to_keysym(virtual_key)
        .ok_or_else(|| format!("无法映射按键 0x{:02X}", virtual_key))?;
    let keycode = *keycodes
        .get(&keysym)
        .ok_or_else(|| format!("键盘映射中找不到 keysym 0x{:X}", keysym))?;
    let mask = modifiers_to_x11(modifiers);

    connection
        .grab_key(false, root, ModMask::from(mask), keycode, GrabMode::ASYNC, GrabMode::ASYNC)
        .map_err(|error| error.to_string())?
        .check()
        .map_err(|error| error.to_string())?;
    grabbed.push((keycode, mask));
    Ok(())
}

/// 我们的修饰位 → X11 modifier mask。
pub fn modifiers_to_x11(modifiers: u32) -> u16 {
    let mut mask = 0u16;
    if modifiers & 1 != 0 {
        mask |= MOD1_MASK;
    }
    if modifiers & 2 != 0 {
        mask |= CONTROL_MASK;
    }
    if modifiers & 4 != 0 {
        mask |= SHIFT_MASK;
    }
    mask
}

fn state_to_modifiers(state: u16) -> u32 {
    let mut modifiers = 0u32;
    if state & MOD1_MASK != 0 {
        modifiers |= 1;
    }
    if state & CONTROL_MASK != 0 {
        modifiers |= 2;
    }
    if state & SHIFT_MASK != 0 {
        modifiers |= 4;
    }
    modifiers
}

fn keycode_to_vk(keycodes: &HashMap<u32, u8>, keycode: u8) -> Option<u32> {
    if let Some((keysym, _)) = keycodes.iter().find(|(_, code)| **code == keycode) {
        keysym_to_vk(*keysym)
    } else {
        None
    }
}

/// keysym → Windows VK（与 vk_to_keysym 对称，覆盖常用键）。
pub fn keysym_to_vk(keysym: u32) -> Option<u32> {
    match keysym {
        0x61..=0x7A => Some(keysym - 0x20),        // a-z → A-Z
        0x30..=0x39 => Some(keysym),               // 0-9
        0xFFBE..=0xFFD5 => Some(0x70 + (keysym - 0xFFBE)), // F1-F24
        0x0020 => Some(0x20),
        0xFF0D => Some(0x0D),
        0xFF09 => Some(0x09),
        0xFF1B => Some(0x1B),
        0xFF08 => Some(0x08),
        0xFFFF => Some(0x2E),
        0xFF63 => Some(0x2D),
        0xFF50 => Some(0x24),
        0xFF57 => Some(0x23),
        0xFF55 => Some(0x21),
        0xFF56 => Some(0x22),
        0xFF51 => Some(0x25),
        0xFF52 => Some(0x26),
        0xFF53 => Some(0x27),
        0xFF54 => Some(0x28),
        _ => None,
    }
}

fn load_keycodes(connection: &RustConnection) -> Result<HashMap<u32, u8>, String> {
    let setup = connection.setup();
    let min = setup.min_keycode;
    let count = setup.max_keycode - setup.min_keycode + 1;
    let reply = connection
        .get_keyboard_mapping(min, count)
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| error.to_string())?;

    let per = reply.keysyms_per_keycode.max(1) as usize;
    let mut map = HashMap::new();
    for (index, keysym) in reply.keysyms.iter().enumerate() {
        if *keysym == 0 {
            continue;
        }
        let keycode = min + (index / per) as u8;
        map.entry(*keysym).or_insert(keycode);
    }
    Ok(map)
}

/// 检查 `/dev/uinput` 是否可写（Wayland 注入的前置条件之一）。
pub fn uinput_available() -> bool {
    std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/uinput")
        .is_ok()
}

/// 按当前会话返回 Linux 能力与降级说明。
pub fn capabilities() -> crate::Capabilities {
    use crate::{BackendKind, SessionKind};
    let session = crate::detect_session(|name| std::env::var(name).ok());
    let mut notes = Vec::new();
    let input = match session {
        SessionKind::X11 => BackendKind::X11XTest,
        SessionKind::Wayland => {
            let portal = crate::linux::portal::PortalProbe::detect();
            notes.push(portal.screenshot_hint.clone());
            notes.push(portal.global_shortcuts_hint.clone());
            if uinput_available() {
                notes.push("Wayland：/dev/uinput 可用，当前版本将使用相对输入（绝对定位需 libei）".to_string());
                BackendKind::LinuxUinput
            } else {
                notes.push("Wayland：/dev/uinput 不可写；请在「只读模式」使用或改用 X11 会话".to_string());
                BackendKind::Unavailable
            }
        }
        _ => BackendKind::Unavailable,
    };
    crate::Capabilities {
        session,
        input,
        record: input,
        hotkey: if session == SessionKind::X11 { BackendKind::X11XTest } else { BackendKind::Unavailable },
        screen: if session == SessionKind::X11 { BackendKind::X11XTest } else { BackendKind::Unavailable },
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_mask_mapping() {
        assert_eq!(modifiers_to_x11(0), 0);
        assert_eq!(modifiers_to_x11(2), CONTROL_MASK);
        assert_eq!(modifiers_to_x11(1 | 4), MOD1_MASK | SHIFT_MASK);
        assert_eq!(state_to_modifiers(CONTROL_MASK), 2);
    }

    #[test]
    fn keysym_roundtrip_for_common_keys() {
        for vk in [0x41u32, 0x5A, 0x30, 0x39, 0x70, 0x71, 0x20, 0x0D, 0x1B] {
            let keysym = crate::linux::vk_to_keysym(vk).expect("可映射");
            assert_eq!(keysym_to_vk(keysym), Some(vk), "vk=0x{vk:02X}");
        }
    }
}




