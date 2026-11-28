//! 会话类型探测：Windows / X11 / Wayland / Android。
//!
//! 真实探测读取环境变量；核心逻辑接受注入函数，便于在任意平台单测。

use crate::{Os, SessionKind};

/// 当前编译目标对应的操作系统。
pub fn current_os() -> Os {
    if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "android") {
        Os::Android
    } else {
        Os::Linux
    }
}

/// 根据环境变量判断会话类型。
pub fn detect_session(get_env: impl Fn(&str) -> Option<String>) -> SessionKind {
    detect_from(current_os(), get_env)
}

/// 可注入 OS 与环境的纯函数（测试用）。
pub fn detect_from(os: Os, get_env: impl Fn(&str) -> Option<String>) -> SessionKind {
    match os {
        Os::Windows => SessionKind::Windows,
        Os::Android => SessionKind::Android,
        Os::Linux => {
            let non_empty = |name: &str| get_env(name).map(|value| !value.trim().is_empty()).unwrap_or(false);
            if non_empty("WAYLAND_DISPLAY") {
                SessionKind::Wayland
            } else if non_empty("DISPLAY") {
                SessionKind::X11
            } else {
                SessionKind::X11 // 无图形环境时按 X11 处理，由后端再报不可用
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string())
    }

    #[test]
    fn windows_session() {
        assert_eq!(detect_from(Os::Windows, env(&[])), SessionKind::Windows);
    }

    #[test]
    fn wayland_preferred_over_x11() {
        let session = detect_from(
            Os::Linux,
            env(&[("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":0")]),
        );
        assert_eq!(session, SessionKind::Wayland);
    }

    #[test]
    fn x11_when_only_display() {
        let session = detect_from(Os::Linux, env(&[("DISPLAY", ":0")]));
        assert_eq!(session, SessionKind::X11);
        assert_eq!(detect_from(Os::Linux, env(&[("DISPLAY", " ")])) , SessionKind::X11);
    }

    #[test]
    fn android_session() {
        assert_eq!(detect_from(Os::Android, env(&[])), SessionKind::Android);
    }
}
