//! 旧版 qingdian v1.3.0 的 `Data/settings.json` 完整模型与迁移工具。
//!
//! 字段名与旧版保持一致（PascalCase），便于直接读取、不丢设置。

use serde::{Deserialize, Serialize};
use std::path::Path;

/// 旧版设置（字段与 v1.3.0 完全对齐）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct LegacySettings {
    pub click_hotkey: u32,
    pub macro_hotkey: u32,
    pub emergency_hotkey: u32,
    pub macro_countdown_seconds: i32,
    pub default_click_interval_ms: i32,
    pub click_limit: i32,
    pub theme: String,
    pub language: String,
    pub click_countdown: bool,
    pub last_macro_name: String,
    pub window_x: i32,
    pub window_y: i32,
    pub window_width: i32,
    pub window_height: i32,
    pub accent_color: String,
    pub auto_start: bool,
    pub minimize_to_tray: bool,
    pub start_minimized: bool,
    pub onboarding_done: bool,
    pub tray_hint_shown: bool,
    pub topmost: bool,
    pub auto_hide_on_run: bool,
    pub beep_kind: i32,
    pub auto_replay_after_recording: bool,
    pub legacy_click_compat: bool,
    pub sound_feedback: bool,
    pub last_tab_index: i32,
    pub record_countdown_seconds: i32,
    pub record_wheel: bool,
    pub record_keys: bool,
    pub record_mouse_move: bool,
    pub simplify_recording: bool,
    pub click_jitter_ms: i32,
    pub click_jitter_px: i32,
    pub last_interval_ms: i32,
    pub click_mode: String,
    pub double_gap_ms: i32,
    pub hold_ms: i32,
    pub burst_count: i32,
    pub burst_pause_ms: i32,
}

impl Default for LegacySettings {
    fn default() -> Self {
        Self {
            click_hotkey: 0x77,     // F8
            macro_hotkey: 0x78,     // F9
            emergency_hotkey: 0x7B, // F12
            macro_countdown_seconds: 2,
            default_click_interval_ms: 100,
            click_limit: 0,
            theme: "Light".into(),
            language: "zh".into(),
            click_countdown: false,
            last_macro_name: String::new(),
            window_x: 0,
            window_y: 0,
            window_width: 1000,
            window_height: 700,
            accent_color: "#0F6CBD".into(),
            auto_start: false,
            minimize_to_tray: false,
            start_minimized: false,
            onboarding_done: false,
            tray_hint_shown: false,
            topmost: false,
            auto_hide_on_run: false,
            beep_kind: 64,
            auto_replay_after_recording: false,
            legacy_click_compat: false,
            sound_feedback: true,
            last_tab_index: 0,
            record_countdown_seconds: 3,
            record_wheel: true,
            record_keys: true,
            record_mouse_move: false,
            simplify_recording: true,
            click_jitter_ms: 0,
            click_jitter_px: 0,
            last_interval_ms: 100,
            click_mode: "Single".into(),
            double_gap_ms: 60,
            hold_ms: 300,
            burst_count: 5,
            burst_pause_ms: 1000,
        }
    }
}

impl LegacySettings {
    /// 从旧版 settings.json 读取。
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("读取 {} 失败：{}", path.display(), error))?;
        serde_json::from_str(&text).map_err(|error| format!("解析设置失败：{}", error))
    }

    /// 保存为旧版格式（备份用）。
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(path, text).map_err(|error| error.to_string())
    }

    /// 热键列表（VK, 修饰键）。
    pub fn hotkeys(&self) -> [(&'static str, u32, u32); 3] {
        [
            ("连点", self.click_hotkey, 0),
            ("录制/宏", self.macro_hotkey, 0),
            ("紧急停止", self.emergency_hotkey, 0),
        ]
    }

    /// 点击间隔（毫秒，保证 ≥1）。
    pub fn interval_ms(&self) -> u64 {
        self.last_interval_ms.max(self.default_click_interval_ms).max(1) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_v130_settings() {
        // 旧版部署里的真实 settings.json（节选完整字段）
        let json = r##"{
            "ClickHotkey": 119, "MacroHotkey": 120, "EmergencyHotkey": 123,
            "MacroCountdownSeconds": 2, "DefaultClickIntervalMs": 100, "ClickLimit": 0,
            "Theme": "Light", "Language": "zh", "ClickCountdown": false,
            "LastMacroName": "20连点-左键50ms",
            "WindowX": 312, "WindowY": 197, "WindowWidth": 1000, "WindowHeight": 700,
            "AccentColor": "#0F6CBD", "AutoStart": false, "MinimizeToTray": false,
            "StartMinimized": false, "OnboardingDone": true, "TrayHintShown": true,
            "Topmost": false, "AutoHideOnRun": false, "BeepKind": 64,
            "AutoReplayAfterRecording": false, "LegacyClickCompat": false,
            "SoundFeedback": true, "LastTabIndex": 2, "RecordCountdownSeconds": 3,
            "RecordWheel": true, "RecordKeys": true, "RecordMouseMove": false,
            "SimplifyRecording": true, "ClickJitterMs": 0, "ClickJitterPx": 0,
            "LastIntervalMs": 100, "ClickMode": "Single", "DoubleGapMs": 60,
            "HoldMs": 300, "BurstCount": 5, "BurstPauseMs": 1000
        }"##;
        let settings: LegacySettings = serde_json::from_str(json).expect("应能解析旧版设置");
        assert_eq!(settings.click_hotkey, 0x77);
        assert_eq!(settings.emergency_hotkey, 0x7B);
        assert_eq!(settings.theme, "Light");
        assert_eq!(settings.window_width, 1000);
        assert!(settings.onboarding_done);
        assert_eq!(settings.interval_ms(), 100);
        assert_eq!(settings.hotkeys()[0].1, 0x77);
    }

    #[test]
    fn defaults_for_missing_fields() {
        let settings: LegacySettings = serde_json::from_str("{}").expect("空对象用默认值");
        assert_eq!(settings.language, "zh");
        assert_eq!(settings.last_interval_ms, 100);
        assert_eq!(settings.click_mode, "Single");
    }

    #[test]
    fn save_and_reload() {
        let base = std::env::current_dir().expect("cwd");
        let directory = base.join("target").join(format!(
            "test-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let path = directory.join("settings.json");
        let mut settings = LegacySettings::default();
        settings.last_interval_ms = 250;
        settings.save(&path).expect("保存");
        let loaded = LegacySettings::load(&path).expect("读取");
        assert_eq!(loaded.interval_ms(), 250);
        std::fs::remove_dir_all(&directory).ok();
    }
}

