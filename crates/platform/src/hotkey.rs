//! Windows 全局热键：独立线程消息循环 + RegisterHotKey。
//!
//! 设计：UI 线程通过 `HotkeyManager::register` 注册，事件从 `receiver` 取；
//! 这样不阻塞任何 UI，也便于以后 Tauri/其它壳复用。

#![cfg(windows)]

use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};

use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostThreadMessageW, TranslateMessage, MSG, WM_APP, WM_HOTKEY,
    WM_QUIT,
};

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_NOREPEAT: u32 = 0x4000;

/// 热键触发事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyEvent {
    pub id: u32,
    pub virtual_key: u32,
}

enum Command {
    Register {
        id: u32,
        virtual_key: u32,
        modifiers: u32,
        reply: Sender<Result<(), String>>,
    },
    Unregister {
        id: u32,
    },
    Stop,
}

/// 全局热键管理器（Drop 时自动注销并结束线程）。
pub struct HotkeyManager {
    commands: Sender<Command>,
    events: Receiver<HotkeyEvent>,
    thread_id: u32,
    next_id: u32,
    registered: Vec<u32>,
    handle: Option<JoinHandle<()>>,
}

impl HotkeyManager {
    pub fn new() -> Result<Self, String> {
        let (command_sender, command_receiver) = channel::<Command>();
        let (event_sender, event_receiver) = channel::<HotkeyEvent>();
        let (ready_sender, ready_receiver) = channel::<u32>();

        let handle = thread::Builder::new()
            .name("qingdian-hotkeys".into())
            .spawn(move || {
                let thread_id = unsafe { GetCurrentThreadId() };
                let _ = ready_sender.send(thread_id);

                loop {
                    let mut message: MSG = unsafe { std::mem::zeroed() };
                    let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                    if result <= 0 {
                        break;
                    }

                    match message.message {
                        WM_HOTKEY => {
                            let _ = event_sender.send(HotkeyEvent {
                                id: message.wParam as u32,
                                virtual_key: message.lParam as u32,
                            });
                        }
                        WM_APP => {
                            // 唤醒后处理注册/注销命令
                            loop {
                                match command_receiver.try_recv() {
                                    Ok(Command::Register {
                                        id,
                                        virtual_key,
                                        modifiers,
                                        reply,
                                    }) => {
                                        let ok = unsafe {
                                            RegisterHotKey(
                                                std::ptr::null_mut(),
                                                id as i32,
                                                modifiers | MOD_NOREPEAT,
                                                virtual_key,
                                            )
                                        } != 0;
                                        let _ = reply.send(if ok {
                                            Ok(())
                                        } else {
                                            Err(format!(
                                                "热键注册失败（可能被占用）：vk=0x{:02X}",
                                                virtual_key
                                            ))
                                        });
                                    }
                                    Ok(Command::Unregister { id }) => {
                                        unsafe { UnregisterHotKey(std::ptr::null_mut(), id as i32) };
                                    }
                                    Ok(Command::Stop) | Err(TryRecvError::Disconnected) => return,
                                    Err(TryRecvError::Empty) => break,
                                }
                            }
                        }
                        _ => {
                            unsafe {
                                TranslateMessage(&message);
                                DispatchMessageW(&message);
                            }
                        }
                    }
                }
            })
            .map_err(|error| format!("创建热键线程失败：{}", error))?;

        let thread_id = ready_receiver
            .recv_timeout(std::time::Duration::from_secs(3))
            .map_err(|_| "热键线程启动超时".to_string())?;

        Ok(Self {
            commands: command_sender,
            events: event_receiver,
            thread_id,
            next_id: 1,
            registered: Vec::new(),
            handle: Some(handle),
        })
    }

    /// 注册热键；modifiers 使用 1=Alt 2=Ctrl 4=Shift（与脚本一致）。
    pub fn register(&mut self, virtual_key: u32, modifiers: u32) -> Result<u32, String> {
        let id = self.next_id;
        self.next_id += 1;

        let (reply_sender, reply_receiver) = channel();
        self.commands
            .send(Command::Register {
                id,
                virtual_key,
                modifiers: modifiers & (MOD_ALT | MOD_CONTROL | MOD_SHIFT),
                reply: reply_sender,
            })
            .map_err(|_| "热键线程已退出".to_string())?;
        self.wake();

        reply_receiver
            .recv_timeout(std::time::Duration::from_secs(3))
            .map_err(|_| "热键注册超时".to_string())??;
        Ok(id)
    }

    /// 重置全部热键（设置保存后立即生效）。
    pub fn reset(&mut self, virtual_keys: &[u32]) -> Result<(), String> {
        let ids: Vec<u32> = self.registered.drain(..).collect();
        for id in ids {
            self.unregister(id);
        }
        for virtual_key in virtual_keys {
            if *virtual_key == 0 {
                continue;
            }
            match self.register(*virtual_key, 0) {
                Ok(id) => self.registered.push(id),
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// 注销热键。
    pub fn unregister(&self, id: u32) {
        if self.commands.send(Command::Unregister { id }).is_ok() {
            self.wake();
        }
    }

    /// 非阻塞取一个热键事件。
    pub fn try_recv(&self) -> Option<HotkeyEvent> {
        self.events.try_recv().ok()
    }

    fn wake(&self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_APP, 0, 0);
        }
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_flags_match_script_bits() {
        // 脚本里 1=Alt 2=Ctrl 4=Shift，与 Win32 的 MOD_* 数值一致
        assert_eq!(MOD_ALT, 0x1);
        assert_eq!(MOD_CONTROL, 0x2);
        assert_eq!(MOD_SHIFT, 0x4);
    }

    #[test]
    #[ignore = "会短暂占用真实全局热键，需手动运行：cargo test -- --ignored"]
    fn register_and_unregister() {
        let mut manager = HotkeyManager::new().expect("热键线程应能启动");
        // F24 几乎不会被其它程序占用
        let id = manager.register(0x87, 0).expect("注册 F24 应成功");
        manager.unregister(id);
    }
}


