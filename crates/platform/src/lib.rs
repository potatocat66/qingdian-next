//! 平台抽象：能力探测 + 后端 trait。
//!
//! 每种能力独立探测、独立降级；Linux 按会话类型选择后端。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    Windows,
    X11,
    Wayland,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    WindowsSendInput,
    X11XTest,
    WaylandLibEi,
    LinuxUinput,
    AndroidAccessibility,
    Unavailable,
}

/// 能力探测结果：每项能力单独给出后端，便于部分降级。
#[derive(Debug, Clone)]
pub struct Capabilities {
    pub session: SessionKind,
    pub input: BackendKind,
    pub record: BackendKind,
    pub hotkey: BackendKind,
    pub screen: BackendKind,
    pub notes: Vec<String>,
}

impl Capabilities {
    pub fn detection_placeholder() -> Self {
        Self {
            session: SessionKind::Windows,
            input: BackendKind::WindowsSendInput,
            record: BackendKind::WindowsSendInput,
            hotkey: BackendKind::WindowsSendInput,
            screen: BackendKind::WindowsSendInput,
            notes: vec!["TODO: implement per-platform detection".into()],
        }
    }
}

pub use clicker::{ClickConfig, ClickEngine, ClickMode, ClickPosition, ClickSnapshot};
pub use record::{to_actions, to_actions_with_moves, RecordedEvent, RecorderState, Sample};
pub use session::{current_os, detect_from, detect_session};

pub trait InputBackend: Send {
    fn click(&self, x: i32, y: i32, button: qingdian_core::MouseButton) -> Result<(), String>;
    fn move_to(&self, x: i32, y: i32) -> Result<(), String>;
    fn key(&self, virtual_key: u32, modifiers: u32) -> Result<(), String>;
    fn scroll(&self, up: bool, notches: i32) -> Result<(), String>;
    fn cursor(&self) -> (i32, i32);
    fn button_down(&self, button: qingdian_core::MouseButton) -> Result<(), String>;
    fn button_up(&self, button: qingdian_core::MouseButton) -> Result<(), String>;
    fn release_all(&self) -> Result<(), String>;

    /// 可选音效反馈（默认无操作）。kind 对应旧版 BeepKind 设置。
    fn beep(&self, _kind: u32) {}
}

pub trait ScreenBackend {
    fn size(&self) -> (i32, i32);
}

pub mod clicker;
pub mod record;
pub mod session;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod hotkey;
#[cfg(windows)]
pub mod runner;
#[cfg(windows)]
pub mod windows;

pub trait HotkeyBackend {
    fn register(&mut self, id: u32, key: u32) -> Result<(), String>;
    fn unregister(&mut self, id: u32);
}










