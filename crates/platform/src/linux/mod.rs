//! Linux 平台后端：X11（XTest/XGrabKey/XGetImage）+ Wayland 能力探测。

pub mod hotkey;
pub mod x11;

pub use hotkey::{capabilities, keysym_to_vk, uinput_available, LinuxHotkeyEvent, LinuxHotkeyManager};
pub use x11::{capture_screen, vk_to_keysym, X11Backend};

use crate::InputBackend;

/// 尝试连接 Linux 输入后端（X11 优先）。
pub fn connect_input() -> Result<Box<dyn InputBackend>, String> {
    let backend = X11Backend::connect()?;
    Ok(Box::new(backend))
}
