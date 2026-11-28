#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// 让 rustc 跟踪前端资源内容：避免只改 HTML 时 Tauri 继续嵌入旧资源
#[allow(dead_code)]
const UI_EMBED_INDEX: &str = include_str!("../ui/index.html");
#[allow(dead_code)]
const UI_EMBED_ISLAND: &str = include_str!("../ui/island.html");

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use qingdian_core::MouseButton;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton as TrayMouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};
use qingdian_platform::{ClickConfig, ClickEngine, ClickMode, ClickPosition};

#[cfg(windows)]
use qingdian_platform::hotkey::HotkeyManager;

/// 精简设置（与前端表单对应，后续与旧版 settings.json 全量兼容）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AppSettings {
    interval_ms: u64,
    limit: u64,
    mode: String,
    button: String,
    jitter_ms: u32,
    jitter_px: i32,
    language: String,
    theme: String,
    topmost: bool,
    sound_feedback: bool,
    window_x: i32,
    window_y: i32,
    window_width: u32,
    window_height: u32,
    hotkey_click: u32,
    hotkey_macro: u32,
    hotkey_emergency: u32,
    position_mode: String,
    position_x: i32,
    position_y: i32,
    countdown_seconds: i32,
    click_countdown: bool,
    auto_hide_on_run: bool,
    auto_replay_after_recording: bool,
    accent_color: String,
    record_wheel: bool,
    record_keys: bool,
    record_mouse_move: bool,
    simplify_recording: bool,
    last_macro_name: String,
    minimize_to_tray: bool,
    beep_kind: i32,
    island_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            interval_ms: 100,
            limit: 0,
            mode: "single".into(),
            button: "left".into(),
            jitter_ms: 0,
            jitter_px: 0,
            language: "zh".into(),
            theme: "light".into(),
            topmost: false,
            sound_feedback: true,
            window_x: 0,
            window_y: 0,
            window_width: 1000,
            window_height: 760,
            hotkey_click: 0x77,
            hotkey_macro: 0x78,
            hotkey_emergency: 0x7B,
            position_mode: "current".into(),
            position_x: 0,
            position_y: 0,
            countdown_seconds: 2,
            click_countdown: false,
            auto_hide_on_run: false,
            auto_replay_after_recording: false,
            accent_color: "#0F6CBD".into(),
            record_wheel: true,
            record_keys: true,
            record_mouse_move: false,
            simplify_recording: true,
            last_macro_name: String::new(),
            minimize_to_tray: false,
            beep_kind: 64,
            island_enabled: true,
        }
    }
}

fn data_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|parent| parent.join("Data")))
        .unwrap_or_else(|| PathBuf::from("Data"))
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

fn normalize_hotkeys(settings: &mut AppSettings) {
    // 旧版 EnsureUniqueHotkeys：三个热键不允许相同，冲突回落 F9/F10/F12
    if settings.hotkey_click == settings.hotkey_macro {
        settings.hotkey_macro = 0x78;
        if settings.hotkey_macro == settings.hotkey_click {
            settings.hotkey_macro = 0x79;
        }
    }
    if settings.hotkey_emergency == settings.hotkey_click
        || settings.hotkey_emergency == settings.hotkey_macro
    {
        settings.hotkey_emergency = 0x7B;
    }
}

fn load_settings_from_disk() -> AppSettings {
    let mut settings = std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    normalize_hotkeys(&mut settings);
    settings
}

#[cfg(windows)]
struct RecordingSession {
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<Vec<qingdian_platform::RecordedEvent>>>,
}

/// 应用共享状态。
struct AppState {
    clicker: Arc<Mutex<Option<ClickEngine>>>,
    config: Arc<Mutex<ClickConfig>>,
    #[cfg(windows)]
    hotkeys: Arc<Mutex<Option<HotkeyManager>>>,
    #[cfg(windows)]
    recording: Arc<Mutex<Option<RecordingSession>>>,
    macro_stop: Arc<std::sync::atomic::AtomicBool>,
    macro_running: Arc<std::sync::atomic::AtomicBool>,
    macro_rounds: Arc<std::sync::atomic::AtomicU64>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            clicker: Arc::new(Mutex::new(None)),
            config: Arc::new(Mutex::new(ClickConfig::default())),
            #[cfg(windows)]
            hotkeys: Arc::new(Mutex::new(None)),
            #[cfg(windows)]
            recording: Arc::new(Mutex::new(None)),
            macro_stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            macro_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            macro_rounds: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        }
    }
}

fn parse_mode(mode: &str) -> ClickMode {
    match mode.to_ascii_lowercase().as_str() {
        "double" => ClickMode::Double,
        "hold" => ClickMode::Hold,
        "alternate" => ClickMode::Alternate,
        "burst" => ClickMode::Burst,
        _ => ClickMode::Single,
    }
}

fn parse_button(button: &str) -> MouseButton {
    match button.to_ascii_lowercase().as_str() {
        "right" => MouseButton::Right,
        "middle" => MouseButton::Middle,
        _ => MouseButton::Left,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_config(
    interval_ms: u64,
    limit: u64,
    mode: &str,
    button: &str,
    jitter_ms: u32,
    jitter_px: i32,
    position_mode: &str,
    position_x: i32,
    position_y: i32,
) -> ClickConfig {
    ClickConfig {
        interval_ms: interval_ms.max(1),
        limit,
        button: parse_button(button),
        mode: parse_mode(mode),
        jitter_ms,
        jitter_px,
        position: if position_mode.eq_ignore_ascii_case("fixed") {
            ClickPosition::Fixed {
                x: position_x,
                y: position_y,
            }
        } else {
            ClickPosition::Current
        },
        ..ClickConfig::default()
    }
}

/// 启动连点（Windows 用 SendInput；其它平台先返回明确错误）。
fn start_click_impl(state: &AppState, config: ClickConfig) -> Result<(), String> {
    if let Ok(mut guard) = state.clicker.lock() {
        if let Some(mut engine) = guard.take() {
            engine.stop();
        }
    }

    #[cfg(windows)]
    let backend: Box<dyn qingdian_platform::InputBackend> =
        Box::new(qingdian_platform::windows::WindowsInput);

    #[cfg(not(windows))]
    let backend: Box<dyn qingdian_platform::InputBackend> = {
        return Err("当前平台尚未接入输入后端（Linux 后端开发中）".to_string());
    };

    let engine = ClickEngine::start(config, backend);
    if let Ok(mut guard) = state.clicker.lock() {
        *guard = Some(engine);
    }
    if let Ok(mut saved) = state.config.lock() {
        *saved = config;
    }
    Ok(())
}

/// 停止连点。
fn stop_click_impl(state: &AppState) {
    if let Ok(mut guard) = state.clicker.lock() {
        if let Some(mut engine) = guard.take() {
            engine.stop();
        }
    }
}

fn is_running(state: &AppState) -> bool {
    state
        .clicker
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|engine| engine.snapshot().running))
        .unwrap_or(false)
}

#[tauri::command]
fn ping() -> String {
    "pong".to_string()
}

#[tauri::command]
fn platform_info() -> serde_json::Value {
    serde_json::json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    })
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
fn start_click(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    interval_ms: u64,
    limit: u64,
    mode: String,
    button: String,
    jitter_ms: u32,
    jitter_px: i32,
    position_mode: String,
    position_x: i32,
    position_y: i32,
) -> Result<String, String> {
    let preferences = load_settings_from_disk();
    if preferences.click_countdown && preferences.countdown_seconds > 0 {
        thread::sleep(Duration::from_secs(preferences.countdown_seconds.min(10) as u64));
    }
    if preferences.auto_hide_on_run {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    }
    let mut config = build_config(
        interval_ms,
        limit,
        &mode,
        &button,
        jitter_ms,
        jitter_px,
        &position_mode,
        position_x,
        position_y,
    );
    let sound = load_settings_from_disk();
    config.beep = sound.sound_feedback;
    config.beep_kind = sound.beep_kind.max(0) as u32;
    start_click_impl(&state, config)?;
    Ok("started".to_string())
}

#[tauri::command]
fn stop_click(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> String {
    stop_click_impl(&state);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
    }
    "stopped".to_string()
}

#[tauri::command]
fn click_status(state: tauri::State<'_, AppState>) -> serde_json::Value {
    let (running, count) = state
        .clicker
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|engine| engine.snapshot()))
        .map(|snapshot| (snapshot.running, snapshot.count))
        .unwrap_or((false, 0));
    serde_json::json!({ "running": running, "count": count })
}

#[tauri::command]
fn run_script_cmd(text: String) -> serde_json::Value {
    #[cfg(windows)]
    {
        let (outcome, host) = qingdian_platform::runner::run_script(&text);
        serde_json::json!({
            "outcome": format!("{:?}", outcome),
            "reports": host.reports,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        serde_json::json!({ "outcome": "unsupported", "reports": ["当前平台尚未接入运行器"] })
    }
}

#[tauri::command]
fn capabilities() -> serde_json::Value {
    #[cfg(windows)]
    {
        let caps = qingdian_platform::windows::capabilities();
        serde_json::json!({
            "session": format!("{:?}", caps.session),
            "input": format!("{:?}", caps.input),
            "record": format!("{:?}", caps.record),
            "hotkey": format!("{:?}", caps.hotkey),
            "screen": format!("{:?}", caps.screen),
        })
    }
    #[cfg(not(windows))]
    {
        serde_json::json!({ "session": "Unsupported", "input": "Unavailable" })
    }
}

#[cfg(windows)]
fn is_recording(state: &AppState) -> bool {
    state
        .recording
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false)
}

#[cfg(windows)]
fn start_recording_impl(state: &AppState) -> Result<(), String> {
    let mut guard = state.recording.lock().map_err(|_| "录制锁失败")?;
    if guard.is_some() {
        return Err("已在录制中".to_string());
    }
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        let mut recorder = qingdian_platform::windows::record::WindowsRecorder::new();
        recorder.record_until(&stop_flag, 10)
    });
    *guard = Some(RecordingSession {
        stop,
        handle: Some(handle),
    });
    Ok(())
}

#[cfg(windows)]
fn stop_recording_impl(state: &AppState) -> Result<serde_json::Value, String> {
    let session = state
        .recording
        .lock()
        .map_err(|_| "录制锁失败")?
        .take();
    let Some(mut session) = session else {
        return Err("当前没有在录制".to_string());
    };
    session.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let events = session
        .handle
        .take()
        .map(|handle| handle.join().unwrap_or_default())
        .unwrap_or_default();

    let recording_preferences = load_settings_from_disk();
    let events: Vec<qingdian_platform::RecordedEvent> = events
        .into_iter()
        .filter(|event| match event {
            qingdian_platform::RecordedEvent::Scroll { .. } => recording_preferences.record_wheel,
            qingdian_platform::RecordedEvent::Key { .. } => recording_preferences.record_keys,
            qingdian_platform::RecordedEvent::Move { .. } => recording_preferences.record_mouse_move,
            qingdian_platform::RecordedEvent::Click { .. } => true,
        })
        .collect();
    let actions = qingdian_platform::to_actions_with_moves(
        &events,
        recording_preferences.record_mouse_move && !recording_preferences.simplify_recording,
    );
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let macro_info = qingdian_core::Macro {
        name: format!("录制_{}", timestamp),
        actions,
        ..qingdian_core::Macro::default()
    };
    let path = qingdian_core::suggest_path(&data_dir(), &macro_info.name);
    qingdian_core::save_file(&path, &macro_info).map_err(|error| error.to_string())?;

    // 录制后自动回放（设置开启时，后台线程执行）
    if load_settings_from_disk().auto_replay_after_recording && !macro_info.actions.is_empty() {
        let replay_actions = macro_info.actions.clone();
        thread::spawn(move || {
            let mut host = qingdian_platform::runner::WindowsHost::default();
            let outcome = qingdian_core::interpreter::run(&replay_actions, &mut host);
            eprintln!("录制回放结束：{:?}", outcome);
        });
    }

    Ok(serde_json::json!({
        "name": macro_info.name,
        "actions": macro_info.actions.len(),
        "path": path.display().to_string(),
    }))
}

#[tauri::command]
fn start_recording(state: tauri::State<'_, AppState>) -> Result<String, String> {
    #[cfg(windows)]
    {
        start_recording_impl(&state)?;
        Ok("recording".to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        Err("当前平台尚未接入录制".to_string())
    }
}

#[tauri::command]
fn stop_recording(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        stop_recording_impl(&state)
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        Err("当前平台尚未接入录制".to_string())
    }
}

#[tauri::command]
fn recording_status(state: tauri::State<'_, AppState>) -> serde_json::Value {
    #[cfg(windows)]
    {
        let recording = state
            .recording
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false);
        serde_json::json!({ "recording": recording })
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        serde_json::json!({ "recording": false })
    }
}

#[tauri::command]
fn import_legacy_settings(path: String) -> Result<serde_json::Value, String> {
    let legacy_directory = std::path::Path::new(&path);
    let legacy = qingdian_core::LegacySettings::load(&legacy_directory.join("settings.json"))?;

    let settings = AppSettings {
        interval_ms: legacy.interval_ms(),
        limit: legacy.click_limit.max(0) as u64,
        mode: legacy.click_mode.to_ascii_lowercase(),
        button: "left".to_string(),
        jitter_ms: legacy.click_jitter_ms.max(0) as u32,
        jitter_px: legacy.click_jitter_px,
        language: legacy.language.clone(),
        theme: legacy.theme.to_ascii_lowercase(),
        topmost: legacy.topmost,
        sound_feedback: legacy.sound_feedback,
        window_x: legacy.window_x,
        window_y: legacy.window_y,
        window_width: legacy.window_width.max(320) as u32,
        window_height: legacy.window_height.max(240) as u32,
        hotkey_click: legacy.click_hotkey,
        hotkey_macro: legacy.macro_hotkey,
        hotkey_emergency: legacy.emergency_hotkey,
        position_mode: "current".into(),
        position_x: 0,
        position_y: 0,
        countdown_seconds: legacy.macro_countdown_seconds,
        click_countdown: legacy.click_countdown,
        auto_hide_on_run: legacy.auto_hide_on_run,
        auto_replay_after_recording: legacy.auto_replay_after_recording,
        accent_color: legacy.accent_color.clone(),
        record_wheel: legacy.record_wheel,
        record_keys: legacy.record_keys,
        record_mouse_move: legacy.record_mouse_move,
        simplify_recording: legacy.simplify_recording,
        last_macro_name: legacy.last_macro_name.clone(),
        minimize_to_tray: legacy.minimize_to_tray,
        beep_kind: legacy.beep_kind,
        island_enabled: true,
    };

    let directory = data_dir();
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let text = serde_json::to_string_pretty(&settings).map_err(|error| error.to_string())?;
    std::fs::write(settings_path(), text).map_err(|error| error.to_string())?;

    // 备份旧设置原文
    let backup = directory.join("legacy_settings.json");
    legacy.save(&backup)?;

    // 复制旧版宏文件（跳过 settings.json / 日志）
    let mut migrated = 0usize;
    let mut copy_errors = Vec::new();
    if let Ok(entries) = std::fs::read_dir(legacy_directory) {
        for entry in entries.flatten() {
            let source = entry.path();
            if source.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            if source.file_name().and_then(|name| name.to_str()) == Some("settings.json") {
                continue;
            }
            let target = directory.join(source.file_name().unwrap_or_default());
            match std::fs::copy(&source, &target) {
                Ok(_) => migrated += 1,
                Err(error) => copy_errors.push(format!("{}：{}", source.display(), error)),
            }
        }
    }

    Ok(serde_json::json!({
        "settings": settings,
        "backup": backup.display().to_string(),
        "migratedMacros": migrated,
        "copyErrors": copy_errors,
        "hotkeys": legacy.hotkeys().iter().map(|(label, virtual_key, modifiers)| {
            serde_json::json!({ "label": label, "virtualKey": virtual_key, "modifiers": modifiers })
        }).collect::<Vec<_>>(),
    }))
}

#[tauri::command]
fn apply_preferences(app: tauri::AppHandle, theme: String, topmost: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let target = match theme.to_ascii_lowercase().as_str() {
            "dark" => Some(tauri::Theme::Dark),
            "light" => Some(tauri::Theme::Light),
            _ => None,
        };
        window.set_theme(target).map_err(|error| error.to_string())?;
        window
            .set_always_on_top(topmost)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn load_macro_for_edit(name: String) -> Result<serde_json::Value, String> {
    let directory = data_dir();
    let entries = std::fs::read_dir(&directory).map_err(|error| error.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        if matches!(
            path.file_name().and_then(|name| name.to_str()),
            Some("settings.json") | Some("legacy_settings.json")
        ) {
            continue;
        }
        if let Ok(Some(macro_info)) = qingdian_core::load_file(&path) {
            if macro_info.name == name {
                let descriptions: Vec<String> = macro_info
                    .actions
                    .iter()
                    .map(|action| action.describe())
                    .collect();
                return Ok(serde_json::json!({
                    "path": path.display().to_string(),
                    "macro": macro_info,
                    "descriptions": descriptions,
                }));
            }
        }
    }
    Err(format!("找不到宏：{}", name))
}

#[tauri::command]
fn save_macro_file(path: String, macro_json: serde_json::Value) -> Result<(), String> {
    let macro_info: qingdian_core::Macro =
        serde_json::from_value(macro_json).map_err(|error| format!("宏数据无效：{}", error))?;
    if macro_info.actions.is_empty() {
        return Err("宏至少需要一个动作".to_string());
    }
    qingdian_core::save_file(std::path::Path::new(&path), &macro_info).map_err(|error| error.to_string())
}

#[tauri::command]
fn validate_script(text: String) -> serde_json::Value {
    let result = qingdian_core::parse(&text);
    serde_json::json!({
        "ok": result.ok(),
        "errors": result.errors,
        "actions": result.actions.len(),
    })
}

#[tauri::command]
fn load_macro_as_script(name: String) -> Result<serde_json::Value, String> {
    let directory = data_dir();
    let entries = std::fs::read_dir(&directory).map_err(|error| error.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        if matches!(
            path.file_name().and_then(|name| name.to_str()),
            Some("settings.json") | Some("legacy_settings.json")
        ) {
            continue;
        }
        if let Ok(Some(macro_info)) = qingdian_core::load_file(&path) {
            if macro_info.name == name {
                let mut actions = macro_info.actions.clone();
                actions.sort_by_key(|action| action.order);
                let text = qingdian_core::export(&actions);
                return Ok(serde_json::json!({ "text": text, "name": name }));
            }
        }
    }
    Err(format!("找不到宏：{}", name))
}

#[tauri::command]
fn save_script_as_macro(name: String, text: String) -> Result<serde_json::Value, String> {
    let parsed = qingdian_core::parse(&text);
    if !parsed.ok() {
        return Err(parsed.errors.join("；"));
    }
    if name.trim().is_empty() {
        return Err("宏名称不能为空".to_string());
    }
    let macro_info = qingdian_core::Macro {
        name: name.trim().to_string(),
        actions: parsed.actions,
        ..qingdian_core::Macro::default()
    };
    let path = qingdian_core::suggest_path(&data_dir(), &macro_info.name);
    qingdian_core::save_file(&path, &macro_info).map_err(|error| error.to_string())?;
    Ok(serde_json::json!({
        "path": path.display().to_string(),
        "actions": macro_info.actions.len(),
        "name": macro_info.name,
    }))
}

#[tauri::command]
fn get_cursor_position() -> serde_json::Value {
    #[cfg(windows)]
    {
        let (x, y) = qingdian_platform::windows::cursor_position();
        serde_json::json!({ "x": x, "y": y })
    }
    #[cfg(not(windows))]
    {
        serde_json::json!({ "x": 0, "y": 0 })
    }
}

fn find_macro_file(name: &str) -> Result<(std::path::PathBuf, qingdian_core::Macro), String> {
    let entries = std::fs::read_dir(data_dir()).map_err(|error| error.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        if matches!(
            path.file_name().and_then(|name| name.to_str()),
            Some("settings.json") | Some("legacy_settings.json")
        ) {
            continue;
        }
        if let Ok(Some(macro_info)) = qingdian_core::load_file(&path) {
            if macro_info.name == name {
                return Ok((path, macro_info));
            }
        }
    }
    Err(format!("找不到宏：{}", name))
}

#[tauri::command]
fn create_macro(name: String) -> Result<serde_json::Value, String> {
    let mut macro_info = qingdian_core::Macro {
        name: name.trim().to_string(),
        ..qingdian_core::Macro::default()
    };
    if macro_info.name.is_empty() {
        return Err("宏名称不能为空".to_string());
    }
    let mut click = qingdian_core::Action::new(qingdian_core::ActionKind::MouseClick);
    click.operation = "Click".to_string();
    click.position_mode = "Current".to_string();
    macro_info.actions.push(click);
    let path = qingdian_core::suggest_path(&data_dir(), &macro_info.name);
    qingdian_core::save_file(&path, &macro_info).map_err(|error| error.to_string())?;
    Ok(serde_json::json!({ "path": path.display().to_string(), "name": macro_info.name }))
}

#[tauri::command]
fn delete_macro(name: String) -> Result<(), String> {
    let (path, _) = find_macro_file(&name)?;
    std::fs::remove_file(path).map_err(|error| error.to_string())
}

#[tauri::command]
fn duplicate_macro(name: String, new_name: String) -> Result<serde_json::Value, String> {
    let (_, mut macro_info) = find_macro_file(&name)?;
    macro_info.name = new_name.trim().to_string();
    macro_info.id = String::new();
    let path = qingdian_core::suggest_path(&data_dir(), &macro_info.name);
    qingdian_core::save_file(&path, &macro_info).map_err(|error| error.to_string())?;
    Ok(serde_json::json!({ "path": path.display().to_string(), "name": macro_info.name }))
}

#[tauri::command]
fn rename_macro(name: String, new_name: String) -> Result<serde_json::Value, String> {
    let (old_path, mut macro_info) = find_macro_file(&name)?;
    macro_info.name = new_name.trim().to_string();
    let path = qingdian_core::suggest_path(&data_dir(), &macro_info.name);
    qingdian_core::save_file(&path, &macro_info).map_err(|error| error.to_string())?;
    std::fs::remove_file(old_path).ok();
    Ok(serde_json::json!({ "path": path.display().to_string(), "name": macro_info.name }))
}

#[tauri::command]
fn save_script_to_macro(path: String, name: String, text: String) -> Result<serde_json::Value, String> {
    let parsed = qingdian_core::parse(&text);
    if !parsed.ok() {
        return Err(parsed.errors.join("；"));
    }
    let mut macro_info = if std::path::Path::new(&path).exists() {
        qingdian_core::load_file(std::path::Path::new(&path))?.unwrap_or_default()
    } else {
        qingdian_core::Macro::default()
    };
    macro_info.name = name.trim().to_string();
    macro_info.actions = parsed.actions;
    qingdian_core::save_file(std::path::Path::new(&path), &macro_info)
        .map_err(|error| error.to_string())?;
    Ok(serde_json::json!({
        "path": path,
        "name": macro_info.name,
        "actions": macro_info.actions.len(),
    }))
}

fn load_named_macro(name: &str) -> Result<qingdian_core::Macro, String> {
    let (_, macro_info) = find_macro_file(name)?;
    Ok(macro_info)
}

fn start_macro_impl(state: &AppState, name: &str, hide_window: bool) -> Result<(), String> {
    if state.macro_running.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("宏已在运行".to_string());
    }
    let mut macro_info = load_named_macro(name)?;
    macro_info
        .actions
        .sort_by_key(|action: &qingdian_core::Action| action.order);
    if macro_info.actions.is_empty() {
        return Err("宏没有动作".to_string());
    }

    let stop = std::sync::Arc::clone(&state.macro_stop);
    let running = std::sync::Arc::clone(&state.macro_running);
    let rounds = std::sync::Arc::clone(&state.macro_rounds);
    stop.store(false, std::sync::atomic::Ordering::Relaxed);
    running.store(true, std::sync::atomic::Ordering::Relaxed);
    rounds.store(0, std::sync::atomic::Ordering::Relaxed);

    let loop_enabled = macro_info.loop_enabled;
    let loop_count = macro_info.loop_count.max(0) as u64;
    let loop_interval = macro_info.loop_interval_ms.max(0) as u64;
    let actions = macro_info.actions.clone();
    let countdown_seconds = load_settings_from_disk().countdown_seconds.max(0) as u64;
    let _ = hide_window;

    std::thread::spawn(move || {
        if countdown_seconds > 0 {
            std::thread::sleep(std::time::Duration::from_secs(countdown_seconds.min(10)));
        }
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            running.store(false, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        let mut round: u64 = 0;
        loop {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let mut host = qingdian_platform::runner::WindowsHost::default();
            let outcome = qingdian_core::interpreter::run(&actions, &mut host);
            round += 1;
            rounds.store(round, std::sync::atomic::Ordering::Relaxed);
            if !matches!(outcome, qingdian_core::Outcome::Completed) {
                break;
            }
            if !loop_enabled {
                break;
            }
            if loop_count > 0 && round >= loop_count {
                break;
            }
            if loop_interval > 0 {
                std::thread::sleep(std::time::Duration::from_millis(loop_interval));
            }
        }
        running.store(false, std::sync::atomic::Ordering::Relaxed);
    });
    Ok(())
}

fn stop_macro_impl(state: &AppState) {
    state
        .macro_stop
        .store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
fn start_macro(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        if let Ok(mut settings) = Mutex::new(load_settings_from_disk()).lock().map(|guard| guard.clone()).map_err(|_| "锁失败".to_string()) {
            settings.last_macro_name = name.clone();
            let directory = data_dir();
            let _ = std::fs::create_dir_all(&directory);
            if let Ok(text) = serde_json::to_string_pretty(&settings) {
                let _ = std::fs::write(settings_path(), text);
            }
        }
        let preferences = load_settings_from_disk();
        if preferences.auto_hide_on_run {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.hide();
            }
        }
        start_macro_impl(&state, &name, preferences.auto_hide_on_run)
    }
    #[cfg(not(windows))]
    {
        let _ = (state, name);
        Err("当前平台尚未接入宏运行".to_string())
    }
}

#[tauri::command]
fn stop_macro(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> String {
    #[cfg(windows)]
    stop_macro_impl(&state);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
    }
    "stopped".to_string()
}

#[tauri::command]
fn macro_status(state: tauri::State<'_, AppState>) -> serde_json::Value {
    serde_json::json!({
        "running": state.macro_running.load(std::sync::atomic::Ordering::Relaxed),
        "rounds": state.macro_rounds.load(std::sync::atomic::Ordering::Relaxed),
    })
}

fn create_island(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(window) = app.get_webview_window("island") {
        let _ = window.show();
        return Ok(window);
    }
    let window = tauri::WebviewWindowBuilder::new(
        app,
        "island",
        tauri::WebviewUrl::App("island.html".into()),
    )
    .title("轻点 · 灵动岛")
    .inner_size(300.0, 60.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .shadow(false)
    .visible(true)
    .build()
    .map_err(|error| error.to_string())?;

    if let Ok(Some(monitor)) = window.current_monitor() {
        let size = monitor.size();
        let _ = window.set_position(tauri::PhysicalPosition::new(
            ((size.width as i32) - 300) / 2,
            10,
        ));
    }
    Ok(window)
}

#[tauri::command]
fn set_island(app: tauri::AppHandle, visible: bool) -> Result<(), String> {
    if visible {
        create_island(&app)?;
    } else if let Some(window) = app.get_webview_window("island") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn focus_main_window(app: tauri::AppHandle) {
    show_main(&app);
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn hide_island(app: tauri::AppHandle) {
    let mut settings = load_settings_from_disk();
    settings.island_enabled = false;
    let directory = data_dir();
    let _ = std::fs::create_dir_all(&directory);
    if let Ok(text) = serde_json::to_string_pretty(&settings) {
        let _ = std::fs::write(settings_path(), text);
    }
    if let Some(window) = app.get_webview_window("island") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn show_island(app: tauri::AppHandle) -> Result<(), String> {
    let mut settings = load_settings_from_disk();
    settings.island_enabled = true;
    let directory = data_dir();
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    if let Ok(text) = serde_json::to_string_pretty(&settings) {
        let _ = std::fs::write(settings_path(), text);
    }
    create_island(&app)?;
    Ok(())
}

#[tauri::command]
fn suspend_hotkeys(state: tauri::State<'_, AppState>) {
    #[cfg(windows)]
    if let Ok(mut guard) = state.hotkeys.lock() {
        if let Some(manager) = guard.as_mut() {
            let _ = manager.reset(&[]);
        }
    }
    #[cfg(not(windows))]
    let _ = state;
}

#[tauri::command]
fn resume_hotkeys(state: tauri::State<'_, AppState>) {
    #[cfg(windows)]
    {
        let settings = load_settings_from_disk();
        if let Ok(mut guard) = state.hotkeys.lock() {
            if let Some(manager) = guard.as_mut() {
                let _ = manager.reset(&[
                    settings.hotkey_click,
                    settings.hotkey_macro,
                    settings.hotkey_emergency,
                ]);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = state;
}

#[tauri::command]
fn load_settings() -> serde_json::Value {
    match serde_json::to_value(load_settings_from_disk()) {
        Ok(value) => value,
        Err(error) => serde_json::json!({ "error": error.to_string() }),
    }
}

#[tauri::command]
fn save_settings(
    state: tauri::State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<(), String> {
    normalize_hotkeys(&mut settings);
    let previous = load_settings_from_disk();
    let directory = data_dir();
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let text = serde_json::to_string_pretty(&settings).map_err(|error| error.to_string())?;
    std::fs::write(settings_path(), text).map_err(|error| error.to_string())?;

    #[cfg(windows)]
    if previous.hotkey_click != settings.hotkey_click
        || previous.hotkey_macro != settings.hotkey_macro
        || previous.hotkey_emergency != settings.hotkey_emergency
    {
        if let Ok(mut guard) = state.hotkeys.lock() {
            if let Some(manager) = guard.as_mut() {
                let _ = manager.reset(&[
                    settings.hotkey_click,
                    settings.hotkey_macro,
                    settings.hotkey_emergency,
                ]);
            }
        }
    }
    // 旧版逻辑：连点页参数会保存到当前选中的宏
    if !settings.last_macro_name.trim().is_empty() {
        if let Ok((macro_path, mut macro_info)) = find_macro_file(&settings.last_macro_name) {
            let mode = match settings.mode.to_ascii_lowercase().as_str() {
                "double" => "Double",
                "hold" => "Hold",
                "alternate" => "Alternate",
                "burst" => "Burst",
                _ => "Single",
            };
            macro_info.click_mode = mode.to_string();
            macro_info.click_interval_ms = settings.interval_ms as i32;
            macro_info.click_jitter_ms = settings.jitter_ms as i32;
            macro_info.click_jitter_px = settings.jitter_px;
            let _ = qingdian_core::save_file(&macro_path, &macro_info);
        }
    }

    #[cfg(not(windows))]
    let _ = state;

    Ok(())
}

#[tauri::command]
fn list_macros() -> serde_json::Value {
    let (macros, errors) = qingdian_core::load_dir(&data_dir());
    let list: Vec<serde_json::Value> = macros
        .iter()
        .map(|macro_info| {
            serde_json::json!({
                "name": macro_info.name,
                "actions": macro_info.actions.len(),
                "loopEnabled": macro_info.loop_enabled,
                "loopCount": macro_info.loop_count,
                "intervalMs": macro_info.loop_interval_ms,
            })
        })
        .collect();
    serde_json::json!({ "macros": list, "errors": errors })
}

#[tauri::command]
fn run_macro_cmd(name: String) -> serde_json::Value {
    let (macros, _) = qingdian_core::load_dir(&data_dir());
    let Some(macro_info) = macros.into_iter().find(|item| item.name == name) else {
        return serde_json::json!({ "outcome": "NotFound", "reports": ["找不到宏：" .to_string() + &name] });
    };

    #[cfg(windows)]
    {
        let preferences = load_settings_from_disk();
        if preferences.countdown_seconds > 0 {
            thread::sleep(Duration::from_secs(preferences.countdown_seconds.min(10) as u64));
        }
        let mut actions = macro_info.actions.clone();
        actions.sort_by_key(|action| action.order);
        let mut host = qingdian_platform::runner::WindowsHost::default();
        let outcome = qingdian_core::interpreter::run(&actions, &mut host);
        serde_json::json!({
            "outcome": format!("{:?}", outcome),
            "reports": host.reports,
        })
    }
    #[cfg(not(windows))]
    {
        serde_json::json!({ "outcome": "Unsupported", "reports": ["当前平台尚未接入运行器"] })
    }
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            ping,
            platform_info,
            start_click,
            stop_click,
            click_status,
            run_script_cmd,
            capabilities,
            load_settings,
            save_settings,
            list_macros,
            run_macro_cmd,
            start_recording,
            stop_recording,
            recording_status,
            import_legacy_settings,
            apply_preferences,
            get_cursor_position,
            load_macro_for_edit,
            save_macro_file,
            create_macro,
            delete_macro,
            start_macro,
            stop_macro,
            macro_status,
            set_island,
            focus_main_window,
            quit_app,
            hide_island,
            show_island,
            suspend_hotkeys,
            resume_hotkeys,
            duplicate_macro,
            rename_macro,
            save_script_to_macro,
            validate_script,
            load_macro_as_script,
            save_script_as_macro
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // 无论隐藏还是退出，都先保存窗口位置与尺寸
                if let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) {
                    let mut settings = load_settings_from_disk();
                    settings.window_x = position.x;
                    settings.window_y = position.y;
                    settings.window_width = size.width;
                    settings.window_height = size.height;
                    let directory = data_dir();
                    let _ = std::fs::create_dir_all(&directory);
                    if let Ok(text) = serde_json::to_string_pretty(&settings) {
                        let _ = std::fs::write(settings_path(), text);
                    }
                }
                let preferences = load_settings_from_disk();
                if !preferences.minimize_to_tray {
                    window.app_handle().exit(0);
                    return;
                }
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(|app| {
            #[cfg(windows)]
            {
                let state = app.state::<AppState>();
                let mut manager = HotkeyManager::new().map_err(|error| {
                    Box::<dyn std::error::Error>::from(error)
                })?;
                let hotkey_settings = load_settings_from_disk();
                let _ = manager.register(hotkey_settings.hotkey_click, 0);
                let _ = manager.register(hotkey_settings.hotkey_macro, 0);
                let _ = manager.register(hotkey_settings.hotkey_emergency, 0);
                if let Ok(mut guard) = state.hotkeys.lock() {
                    *guard = Some(manager);
                }

                let handle = app.handle().clone();
                thread::spawn(move || loop {
                    thread::sleep(Duration::from_millis(50));
                    let state = handle.state::<AppState>();
                    let event = state
                        .hotkeys
                        .lock()
                        .ok()
                        .and_then(|guard| guard.as_ref().and_then(|manager| manager.try_recv()));
                    if let Some(event) = event {
                        let hotkeys = load_settings_from_disk();
                        if event.virtual_key == hotkeys.hotkey_click {
                            if is_running(&state) {
                                stop_click_impl(&state);
                            } else {
                                let config = state
                                    .config
                                    .lock()
                                    .map(|config| *config)
                                    .unwrap_or_default();
                                let _ = start_click_impl(&state, config);
                            }
                        } else if event.virtual_key == hotkeys.hotkey_emergency {
                            stop_click_impl(&state);
                            let _ = stop_recording_impl(&state);
                            stop_macro_impl(&state);
                        } else if event.virtual_key == hotkeys.hotkey_macro {
                            if state.macro_running.load(std::sync::atomic::Ordering::Relaxed) {
                                stop_macro_impl(&state);
                            } else {
                                let settings = load_settings_from_disk();
                                let name = if settings.last_macro_name.trim().is_empty() {
                                    qingdian_core::load_dir(&data_dir()).0.first().map(|item| item.name.clone())
                                } else {
                                    Some(settings.last_macro_name.clone())
                                };
                                if let Some(name) = name {
                                    let preferences = load_settings_from_disk();
                                    if preferences.auto_hide_on_run {
                                        if let Some(window) = handle.get_webview_window("main") {
                                            let _ = window.hide();
                                        }
                                    }
                                    let _ = start_macro_impl(&state, &name, preferences.auto_hide_on_run);
                                }
                            }
                        }
                    }
                });
            }

            if load_settings_from_disk().island_enabled {
                let _ = create_island(app.handle());
            }

            // 恢复窗口状态与主题
            let saved_settings = load_settings_from_disk();
            if let Some(window) = app.get_webview_window("main") {
                if saved_settings.window_x != 0 || saved_settings.window_y != 0 {
                    let _ = window.set_position(tauri::PhysicalPosition::new(
                        saved_settings.window_x,
                        saved_settings.window_y,
                    ));
                }
                let _ = window.set_size(tauri::PhysicalSize::new(
                    saved_settings.window_width.max(320),
                    saved_settings.window_height.max(240),
                ));
                let theme = match saved_settings.theme.to_ascii_lowercase().as_str() {
                    "dark" => Some(tauri::Theme::Dark),
                    "light" => Some(tauri::Theme::Light),
                    _ => None,
                };
                let _ = window.set_theme(theme);
                let _ = window.set_always_on_top(saved_settings.topmost);
            }
            // 托盘：显示 / 开始连点 / 停止 / 退出
            let show_item = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
            let start_item = MenuItem::with_id(app, "start", "开始/停止连点", true, None::<&str>)?;
            let stop_item = MenuItem::with_id(app, "stop", "停止", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &start_item, &stop_item, &quit_item])?;

            let tray = TrayIconBuilder::with_id("main")
                .icon(tauri::image::Image::from_bytes(include_bytes!("../assets/icon.ico"))?)
                .tooltip("轻点")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main(app),
                    "start" => {
                        let state = app.state::<AppState>();
                        if is_running(&state) {
                            stop_click_impl(&state);
                        } else {
                            let config = state.config.lock().map(|config| *config).unwrap_or_default();
                            let _ = start_click_impl(&state, config);
                        }
                    }
                    "stop" => {
                        let state = app.state::<AppState>();
                        stop_click_impl(&state);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: TrayMouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            // 托盘需要长期存活
            std::mem::forget(tray);

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("运行 Tauri 应用失败");
}



























