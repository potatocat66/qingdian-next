//! Linux 平台后端：当前提供 X11（XTest/XGetImage），Wayland 后续补 libei/uinput。

pub mod x11;

pub use x11::{capabilities, capture_screen, vk_to_keysym, X11Backend};

use crate::InputBackend;

/// 尝试连接 Linux 输入后端（X11 优先）。
pub fn connect_input() -> Result<Box<dyn InputBackend>, String> {
    let backend = X11Backend::connect()?;
    Ok(Box::new(backend))
}
