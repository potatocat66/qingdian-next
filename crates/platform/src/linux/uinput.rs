//! Wayland 会话下的输入注入：通过 `/dev/uinput` 创建虚拟输入设备。
//!
//! 限制：uinput 只能发送**相对**移动事件，无法直接设置光标绝对坐标；
//! 在 Wayland 下拿不到全局光标位置，因此绝对坐标点击由上层策略处理
//! （当前实现把 `move_to(x, y)` 视为相对移动，并维护自己的参考位置）。

#![cfg(target_os = "linux")]

use crate::{InputBackend, ScreenBackend};
use qingdian_core::MouseButton;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::io::AsRawFd;

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_REL: u16 = 0x02;
const SYN_REPORT: u16 = 0x00;
const REL_X: u16 = 0x00;
const REL_Y: u16 = 0x01;
const REL_WHEEL: u16 = 0x08;

const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;

const KEY_LEFTCTRL: u16 = 29;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_LEFTALT: u16 = 56;

#[repr(C)]
#[derive(Clone, Copy)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UInputSetup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}

#[repr(C)]
struct InputEvent {
    time: libc::timeval,
    type_: u16,
    code: u16,
    value: i32,
}

const fn iow(type_: u8, number: u8, size: usize) -> libc::c_ulong {
    ((1u64 << 30) | ((size as u64) << 16) | ((type_ as u64) << 8) | number as u64) as libc::c_ulong
}

const fn io(type_: u8, number: u8) -> libc::c_ulong {
    (((type_ as u64) << 8) | number as u64) as libc::c_ulong
}

const UI_DEV_CREATE: libc::c_ulong = io(b'U', 1);
const UI_DEV_DESTROY: libc::c_ulong = io(b'U', 2);
const UI_DEV_SETUP: libc::c_ulong = iow(b'U', 3, std::mem::size_of::<UInputSetup>());
const UI_SET_EVBIT: libc::c_ulong = iow(b'U', 100, std::mem::size_of::<i32>());
const UI_SET_KEYBIT: libc::c_ulong = iow(b'U', 101, std::mem::size_of::<i32>());
const UI_SET_RELBIT: libc::c_ulong = iow(b'U', 102, std::mem::size_of::<i32>());

/// uinput 虚拟设备后端。
pub struct UinputBackend {
    device: File,
    position: std::cell::Cell<(i32, i32)>,
}

impl UinputBackend {
    pub fn create(name: &str) -> Result<Self, String> {
        let device = OpenOptions::new()
            .write(true)
            .open("/dev/uinput")
            .map_err(|error| format!("打开 /dev/uinput 失败：{}（需要 udev 规则或 root）", error))?;

        let enable = |request: libc::c_ulong, value: i32| -> Result<(), String> {
            let result = unsafe { libc::ioctl(device.as_raw_fd(), request, value) };
            if result < 0 {
                Err(format!("uinput ioctl 失败：{:?}", std::io::Error::last_os_error()))
            } else {
                Ok(())
            }
        };

        enable(UI_SET_EVBIT, EV_KEY as i32)?;
        enable(UI_SET_EVBIT, EV_REL as i32)?;
        enable(UI_SET_EVBIT, EV_SYN as i32)?;
        for button in [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE] {
            enable(UI_SET_KEYBIT, button as i32)?;
        }
        for keycode in vk_keycodes() {
            enable(UI_SET_KEYBIT, keycode as i32)?;
        }
        for rel in [REL_X, REL_Y, REL_WHEEL] {
            enable(UI_SET_RELBIT, rel as i32)?;
        }

        let mut name_bytes = [0u8; 80];
        for (index, byte) in name.as_bytes().iter().take(79).enumerate() {
            name_bytes[index] = *byte;
        }
        let setup = UInputSetup {
            id: InputId {
                bustype: 0x03, // BUS_USB
                vendor: 0x1234,
                product: 0x5678,
                version: 1,
            },
            name: name_bytes,
            ff_effects_max: 0,
        };
        unsafe {
            let result = libc::ioctl(device.as_raw_fd(), UI_DEV_SETUP, &setup);
            if result < 0 {
                return Err(format!(
                    "uinput 设置设备失败：{:?}",
                    std::io::Error::last_os_error()
                ));
            }
            let result = libc::ioctl(device.as_raw_fd(), UI_DEV_CREATE);
            if result < 0 {
                return Err(format!(
                    "uinput 创建设备失败：{:?}",
                    std::io::Error::last_os_error()
                ));
            }
        }

        Ok(Self {
            device,
            position: std::cell::Cell::new((0, 0)),
        })
    }

    fn emit(&self, type_: u16, code: u16, value: i32) -> Result<(), String> {
        let event = InputEvent {
            time: libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            },
            type_,
            code,
            value,
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(
                &event as *const InputEvent as *const u8,
                std::mem::size_of::<InputEvent>(),
            )
        };
        let mut device = &self.device;
        device
            .write_all(bytes)
            .map_err(|error| format!("写入 uinput 失败：{}", error))
    }

    fn sync(&self) -> Result<(), String> {
        self.emit(EV_SYN, SYN_REPORT, 0)
    }

    fn rel(&self, code: u16, value: i32) -> Result<(), String> {
        self.emit(EV_REL, code, value)?;
        self.sync()
    }

    fn button_event(&self, button: u16, press: bool) -> Result<(), String> {
        self.emit(EV_KEY, button, if press { 1 } else { 0 })?;
        self.sync()
    }

    fn key_event(&self, keycode: u16, press: bool) -> Result<(), String> {
        self.emit(EV_KEY, keycode, if press { 1 } else { 0 })?;
        self.sync()
    }
}

impl Drop for UinputBackend {
    fn drop(&mut self) {
        unsafe {
            libc::ioctl(self.device.as_raw_fd(), UI_DEV_DESTROY);
        }
    }
}

impl InputBackend for UinputBackend {
    fn click(&self, x: i32, y: i32, button: MouseButton) -> Result<(), String> {
        self.move_to(x, y)?;
        let code = button_code(button);
        self.button_event(code, true)?;
        self.button_event(code, false)
    }

    /// 相对移动：以当前记录位置为基准。
    fn move_to(&self, x: i32, y: i32) -> Result<(), String> {
        let (current_x, current_y) = self.position.get();
        let dx = x - current_x;
        let dy = y - current_y;
        self.position.set((x, y));
        if dx != 0 {
            self.rel(REL_X, dx)?;
        }
        if dy != 0 {
            self.rel(REL_Y, dy)?;
        }
        Ok(())
    }

    fn key(&self, virtual_key: u32, modifiers: u32) -> Result<(), String> {
        let keycode = vk_to_keycode(virtual_key)
            .ok_or_else(|| format!("无法映射按键 0x{:02X}", virtual_key))?;
        let mut pressed = Vec::new();
        if modifiers & 2 != 0 {
            pressed.push(KEY_LEFTCTRL);
        }
        if modifiers & 1 != 0 {
            pressed.push(KEY_LEFTALT);
        }
        if modifiers & 4 != 0 {
            pressed.push(KEY_LEFTSHIFT);
        }
        for code in &pressed {
            self.key_event(*code, true)?;
        }
        self.key_event(keycode, true)?;
        self.key_event(keycode, false)?;
        for code in pressed.iter().rev() {
            self.key_event(*code, false)?;
        }
        Ok(())
    }

    fn scroll(&self, up: bool, notches: i32) -> Result<(), String> {
        self.rel(REL_WHEEL, if up { notches.max(1) } else { -notches.max(1) })
    }

    fn cursor(&self) -> (i32, i32) {
        self.position.get()
    }

    fn button_down(&self, button: MouseButton) -> Result<(), String> {
        self.button_event(button_code(button), true)
    }

    fn button_up(&self, button: MouseButton) -> Result<(), String> {
        self.button_event(button_code(button), false)
    }

    fn release_all(&self) -> Result<(), String> {
        for button in [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE] {
            self.button_event(button, false)?;
        }
        for code in [KEY_LEFTCTRL, KEY_LEFTSHIFT, KEY_LEFTALT] {
            self.key_event(code, false)?;
        }
        Ok(())
    }
}

impl ScreenBackend for UinputBackend {
    fn size(&self) -> (i32, i32) {
        // uinput 无法获取屏幕尺寸；Wayland 下由 portal 提供，暂返回 0 表示未知
        (0, 0)
    }
}

fn button_code(button: MouseButton) -> u16 {
    match button {
        MouseButton::Left => BTN_LEFT,
        MouseButton::Right => BTN_RIGHT,
        MouseButton::Middle => BTN_MIDDLE,
    }
}

fn vk_keycodes() -> Vec<u16> {
    (0x41..=0x5A)
        .filter_map(vk_to_keycode)
        .chain((0x30..=0x39).filter_map(vk_to_keycode))
        .chain((0x70..=0x87).filter_map(vk_to_keycode))
        .chain([0x20u32, 0x0D, 0x09, 0x1B, 0x08, 0x2E, 0x2D, 0x24, 0x23, 0x21, 0x22, 0x25, 0x26, 0x27, 0x28]
            .iter()
            .filter_map(|vk| vk_to_keycode(*vk)))
        .collect()
}

/// Windows VK → Linux input keycode（evdev）。
pub fn vk_to_keycode(vk: u32) -> Option<u16> {
    let code = match vk {
        0x41..=0x5A => {
            // A-Z：KEY_A=30 起按字母表顺序
            const LETTERS: [u16; 26] = [
                30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22,
                47, 17, 45, 21, 44,
            ];
            LETTERS[(vk - 0x41) as usize]
        }
        0x31..=0x39 => {
            const DIGITS: [u16; 9] = [2, 3, 4, 5, 6, 7, 8, 9, 10];
            DIGITS[(vk - 0x31) as usize]
        }
        0x30 => 11, // 0
        0x70..=0x87 => {
            // F1-F10 连续，F11/F12 在后面
            match vk - 0x70 {
                0..=9 => 59 + (vk - 0x70) as u16,
                10 => 87,
                11 => 88,
                _ => return None,
            }
        }
        0x20 => 57,  // space
        0x0D => 28,  // enter
        0x09 => 15,  // tab
        0x1B => 1,   // esc
        0x08 => 14,  // backspace
        0x2E => 111, // delete
        0x2D => 110, // insert
        0x24 => 102, // home
        0x23 => 107, // end
        0x21 => 104, // page up
        0x22 => 109, // page down
        0x25 => 105, // left
        0x26 => 103, // up
        0x27 => 106, // right
        0x28 => 108, // down
        _ => return None,
    };
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_and_digit_keycodes() {
        assert_eq!(vk_to_keycode(0x41), Some(30)); // A
        assert_eq!(vk_to_keycode(0x51), Some(16)); // Q
        assert_eq!(vk_to_keycode(0x30), Some(11)); // 0
        assert_eq!(vk_to_keycode(0x35), Some(6)); // 5
        assert_eq!(vk_to_keycode(0x7B), Some(88)); // F12
        assert_eq!(vk_to_keycode(0x999), None);
    }

    #[test]
    fn special_keys() {
        assert_eq!(vk_to_keycode(0x0D), Some(28));
        assert_eq!(vk_to_keycode(0x20), Some(57));
        assert_eq!(vk_to_keycode(0x26), Some(103));
    }
}
