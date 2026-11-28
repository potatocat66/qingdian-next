//! Linux 桌面 portal 能力探测（GlobalShortcuts / Screenshot / RemoteDesktop）。
//!
//! 说明：真正接入 portal 需要 D-Bus 客户端（zbus）。当前先做**能力探测与降级提示**，
//! 避免用户在 Wayland 下误以为热键/截图不可用而没有解释。

#![cfg(target_os = "linux")]

/// 是否存在 D-Bus 会话总线（portal 的前置条件）。
pub fn session_bus_available() -> bool {
    if std::env::var("DBUS_SESSION_BUS_ADDRESS")
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        return true;
    }
    // 常见路径：/run/user/<uid>/bus
    let uid = unsafe { libc::getuid() };
    std::path::Path::new(&format!("/run/user/{}/bus", uid)).exists()
}

/// 桌面环境名称（用于提示）。
pub fn desktop_hint() -> String {
    std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
        .unwrap_or_else(|_| "unknown".to_string())
}

/// 探测结果（供能力报告使用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortalProbe {
    pub session_bus: bool,
    pub desktop: String,
    /// GlobalShortcuts portal 计划用途：Wayland 全局热键
    pub global_shortcuts_hint: String,
    /// Screenshot portal 计划用途：Wayland 截图找图
    pub screenshot_hint: String,
}

impl PortalProbe {
    pub fn detect() -> Self {
        let session_bus = session_bus_available();
        let desktop = desktop_hint();
        let (global_shortcuts_hint, screenshot_hint) = if session_bus {
            (
                "GlobalShortcuts portal 可用（待接入）：Wayland 全局热键".to_string(),
                "Screenshot portal 可用（待接入）：Wayland 截图找图".to_string(),
            )
        } else {
            (
                "无 D-Bus 会话：Wayland 全局热键不可用，需用桌面环境自带快捷键".to_string(),
                "无 D-Bus 会话：截图找图不可用；建议切换到 X11 会话".to_string(),
            )
        };
        Self {
            session_bus,
            desktop,
            global_shortcuts_hint,
            screenshot_hint,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_returns_consistent_hints() {
        let probe = PortalProbe::detect();
        if probe.session_bus {
            assert!(probe.global_shortcuts_hint.contains("可用"));
        } else {
            assert!(probe.global_shortcuts_hint.contains("不可用"));
        }
        assert!(!probe.desktop.is_empty());
    }
}
