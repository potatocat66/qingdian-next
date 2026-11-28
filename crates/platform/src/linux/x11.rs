//! Linux X11 后端：XTest 输入注入、光标/屏幕、XGetImage 截图。
//!
//! Wayland 会话下本模块仍可连接 XWayland，但坐标仅对 XWayland 窗口有效；
//! 真正的 Wayland 注入将由 libei/uinput 后端提供（后续轮次）。

#![cfg(target_os = "linux")]

use crate::{BackendKind, Capabilities, InputBackend, ScreenBackend, SessionKind};
use qingdian_core::MouseButton;
use std::collections::HashMap;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, Window};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const BUTTON_PRESS: u8 = 4;
const BUTTON_RELEASE: u8 = 5;
const MOTION_NOTIFY: u8 = 6;

/// X11 输入/截图后端。
pub struct X11Backend {
    connection: RustConnection,
    root: Window,
    keycodes: HashMap<u32, u8>,
}

impl X11Backend {
    pub fn connect() -> Result<Self, String> {
        let (connection, screen_number) =
            RustConnection::connect(None).map_err(|error| format!("连接 X11 失败：{}", error))?;
        let root = connection.setup().roots[screen_number].root;
        let keycodes = load_keycodes(&connection)?;
        Ok(Self {
            connection,
            root,
            keycodes,
        })
    }

    fn button(&self, button: u8, press: bool) -> Result<(), String> {
        self.connection
            .xtest_fake_input(
                if press { BUTTON_PRESS } else { BUTTON_RELEASE },
                button,
                0,
                self.root,
                0,
                0,
                0,
            )
            .map_err(|error| error.to_string())?
            .check()
            .map_err(|error| error.to_string())
    }

    fn keycode(&self, virtual_key: u32) -> Result<u8, String> {
        let keysym = vk_to_keysym(virtual_key)
            .ok_or_else(|| format!("无法映射按键 0x{:02X}", virtual_key))?;
        self.keycodes
            .get(&keysym)
            .copied()
            .ok_or_else(|| format!("键盘映射中找不到 keysym 0x{:X}", keysym))
    }

    fn key_event(&self, keycode: u8, press: bool) -> Result<(), String> {
        self.connection
            .xtest_fake_input(
                if press { KEY_PRESS } else { KEY_RELEASE },
                keycode,
                0,
                self.root,
                0,
                0,
                0,
            )
            .map_err(|error| error.to_string())?
            .check()
            .map_err(|error| error.to_string())
    }
}

impl InputBackend for X11Backend {
    fn click(&self, x: i32, y: i32, button: MouseButton) -> Result<(), String> {
        self.move_to(x, y)?;
        let code = match button {
            MouseButton::Left => 1,
            MouseButton::Middle => 2,
            MouseButton::Right => 3,
        };
        self.button(code, true)?;
        self.button(code, false)
    }

    fn move_to(&self, x: i32, y: i32) -> Result<(), String> {
        self.connection
            .xtest_fake_input(
                MOTION_NOTIFY,
                0,
                0,
                self.root,
                x.clamp(0, i16::MAX as i32) as i16,
                y.clamp(0, i16::MAX as i32) as i16,
                0,
            )
            .map_err(|error| error.to_string())?
            .check()
            .map_err(|error| error.to_string())
    }

    fn key(&self, virtual_key: u32, modifiers: u32) -> Result<(), String> {
        let mut pressed = Vec::new();
        if modifiers & 2 != 0 {
            pressed.push(self.keycode(0x11)?); // Ctrl
        }
        if modifiers & 1 != 0 {
            pressed.push(self.keycode(0x12)?); // Alt
        }
        if modifiers & 4 != 0 {
            pressed.push(self.keycode(0x10)?); // Shift
        }

        for keycode in &pressed {
            self.key_event(*keycode, true)?;
        }
        let keycode = self.keycode(virtual_key)?;
        self.key_event(keycode, true)?;
        self.key_event(keycode, false)?;
        for keycode in pressed.iter().rev() {
            self.key_event(*keycode, false)?;
        }
        Ok(())
    }

    fn scroll(&self, up: bool, notches: i32) -> Result<(), String> {
        let code = if up { 4 } else { 5 };
        for _ in 0..notches.max(1) {
            self.button(code, true)?;
            self.button(code, false)?;
        }
        Ok(())
    }

    fn cursor(&self) -> (i32, i32) {
        match self.connection.query_pointer(self.root) {
            Ok(cookie) => match cookie.reply() {
                Ok(reply) => (reply.root_x as i32, reply.root_y as i32),
                Err(_) => (0, 0),
            },
            Err(_) => (0, 0),
        }
    }

    fn button_down(&self, button: MouseButton) -> Result<(), String> {
        let code = match button {
            MouseButton::Left => 1,
            MouseButton::Middle => 2,
            MouseButton::Right => 3,
        };
        self.button(code, true)
    }

    fn button_up(&self, button: MouseButton) -> Result<(), String> {
        let code = match button {
            MouseButton::Left => 1,
            MouseButton::Middle => 2,
            MouseButton::Right => 3,
        };
        self.button(code, false)
    }

    fn release_all(&self) -> Result<(), String> {
        self.button(1, false)?;
        self.button(2, false)?;
        self.button(3, false)?;
        Ok(())
    }
}

impl ScreenBackend for X11Backend {
    fn size(&self) -> (i32, i32) {
        let setup = self.connection.setup();
        let root = &setup.roots[setup.roots.len() - 1];
        (root.width_in_pixels as i32, root.height_in_pixels as i32)
    }
}

/// 截取整屏，返回 RGBA 图像。
pub fn capture_screen(backend: &X11Backend) -> Result<qingdian_core::image::Image, String> {
    let (width, height) = backend.size();
    let reply = backend
        .connection
        .get_image(
            ImageFormat::Z_PIXMAP,
            backend.root,
            0,
            0,
            width as u16,
            height as u16,
            !0,
        )
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| error.to_string())?;

    // depth 24 的 ZPixmap 为 BGRX（小端）
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for pixel in reply.data.chunks_exact(4) {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    Ok(qingdian_core::image::Image::from_rgba(
        width as usize,
        height as usize,
        rgba,
    ))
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

/// 把 Windows 风格的虚拟键码映射为 X11 keysym（纯函数，可单测）。
pub fn vk_to_keysym(vk: u32) -> Option<u32> {
    match vk {
        0x30..=0x39 => Some(vk),                     // 0-9
        0x41..=0x5A => Some(vk + 0x20),              // A-Z → 小写 keysym
        0x70..=0x87 => Some(0xFFBE + (vk - 0x70)),   // F1-F24
        0x20 => Some(0x0020),                        // space
        0x0D => Some(0xFF0D),                        // enter
        0x09 => Some(0xFF09),                        // tab
        0x1B => Some(0xFF1B),                        // esc
        0x08 => Some(0xFF08),                        // backspace
        0x2E => Some(0xFFFF),                        // delete
        0x2D => Some(0xFF63),                        // insert
        0x24 => Some(0xFF50),                        // home
        0x23 => Some(0xFF57),                        // end
        0x21 => Some(0xFF55),                        // page up
        0x22 => Some(0xFF56),                        // page down
        0x25 => Some(0xFF51),                        // left
        0x26 => Some(0xFF52),                        // up
        0x27 => Some(0xFF53),                        // right
        0x28 => Some(0xFF54),                        // down
        0x10 => Some(0xFFE1),                        // shift
        0x11 => Some(0xFFE3),                        // ctrl
        0x12 => Some(0xFFE9),                        // alt
        _ => None,
    }
}

/// Linux 平台能力探测。
pub fn capabilities() -> Capabilities {
    let session = crate::detect_session(|name| std::env::var(name).ok());
    let x11 = match session {
        SessionKind::X11 | SessionKind::Wayland => BackendKind::X11XTest,
        _ => BackendKind::Unavailable,
    };
    let mut notes = Vec::new();
    if session == SessionKind::Wayland {
        notes.push("Wayland 会话：当前仅支持 XWayland 窗口；原生注入需 libei/uinput（后续）".to_string());
    }
    Capabilities {
        session,
        input: x11,
        record: x11,
        hotkey: x11,
        screen: x11,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vk_mapping_for_letters_and_fkeys() {
        assert_eq!(vk_to_keysym(0x41), Some(0x61)); // A → a
        assert_eq!(vk_to_keysym(0x5A), Some(0x7A)); // Z → z
        assert_eq!(vk_to_keysym(0x71), Some(0xFFBE)); // F2
        assert_eq!(vk_to_keysym(0x20), Some(0x0020));
        assert_eq!(vk_to_keysym(0x1234), None);
    }

    #[test]
    fn modifier_keysyms() {
        assert_eq!(vk_to_keysym(0x11), Some(0xFFE3));
        assert_eq!(vk_to_keysym(0x10), Some(0xFFE1));
        assert_eq!(vk_to_keysym(0x12), Some(0xFFE9));
    }
}
