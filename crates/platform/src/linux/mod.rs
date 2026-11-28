//! Linux 平台后端：X11（XTest/XGrabKey/XGetImage）、Wayland（uinput）。

pub mod hotkey;
pub mod portal;
pub mod record;
pub mod uinput;
pub mod x11;

pub use hotkey::{capabilities, keysym_to_vk, uinput_available, LinuxHotkeyEvent, LinuxHotkeyManager};
pub use portal::PortalProbe;
pub use record::X11Recorder;
pub use uinput::{vk_to_keycode, UinputBackend};
pub use x11::{capture_screen, vk_to_keysym, X11Backend};

use crate::InputBackend;

/// 按会话选择输入后端：X11 优先，Wayland 用 uinput，都不可用时报错。
pub fn connect_input() -> Result<Box<dyn InputBackend>, String> {
    if std::env::var("DISPLAY").map(|value| !value.trim().is_empty()).unwrap_or(false)
        && !std::env::var("WAYLAND_DISPLAY").map(|value| !value.trim().is_empty()).unwrap_or(false)
    {
        return Ok(Box::new(X11Backend::connect()?));
    }
    if uinput_available() {
        return Ok(Box::new(UinputBackend::create("qingdian-virtual-input")?));
    }
    if let Ok(backend) = X11Backend::connect() {
        return Ok(Box::new(backend));
    }
    Err("没有可用的 Linux 输入后端（X11 连接失败且 /dev/uinput 不可写）".to_string())
}


