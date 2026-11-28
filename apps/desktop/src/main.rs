#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use qingdian_core::MouseButton;
use qingdian_platform::{ClickConfig, ClickEngine, ClickMode, ClickPosition};

#[cfg(windows)]
use qingdian_platform::hotkey::HotkeyManager;

/// 应用共享状态。
struct AppState {
    clicker: Arc<Mutex<Option<ClickEngine>>>,
    config: Arc<Mutex<ClickConfig>>,
    #[cfg(windows)]
    hotkeys: Arc<Mutex<Option<HotkeyManager>>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            clicker: Arc::new(Mutex::new(None)),
            config: Arc::new(Mutex::new(ClickConfig::default())),
            #[cfg(windows)]
            hotkeys: Arc::new(Mutex::new(None)),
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

fn build_config(
    interval_ms: u64,
    limit: u64,
    mode: &str,
    button: &str,
    jitter_ms: u32,
    jitter_px: i32,
) -> ClickConfig {
    ClickConfig {
        interval_ms: interval_ms.max(1),
        limit,
        button: parse_button(button),
        mode: parse_mode(mode),
        jitter_ms,
        jitter_px,
        position: ClickPosition::Current,
        ..ClickConfig::default()
    }
}

/// 启动连点（Windows 用 SendInput；其它平台先返回明确错误）。
pub fn start_click_impl(state: &AppState, config: ClickConfig) -> Result<(), String> {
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
pub fn stop_click_impl(state: &AppState) {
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
    state: tauri::State<'_, AppState>,
    interval_ms: u64,
    limit: u64,
    mode: String,
    button: String,
    jitter_ms: u32,
    jitter_px: i32,
) -> Result<String, String> {
    let config = build_config(interval_ms, limit, &mode, &button, jitter_ms, jitter_px);
    start_click_impl(&state, config)?;
    Ok("started".to_string())
}

#[tauri::command]
fn stop_click(state: tauri::State<'_, AppState>) -> String {
    stop_click_impl(&state);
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

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            ping,
            platform_info,
            start_click,
            stop_click,
            click_status,
            run_script_cmd,
            capabilities
        ])
        .setup(|app| {
            #[cfg(windows)]
            {
                use tauri::Manager;

                let state = app.state::<AppState>();
                let mut manager = HotkeyManager::new().map_err(|error| {
                    Box::<dyn std::error::Error>::from(error)
                })?;
                let _ = manager.register(0x77, 0); // F8 开始/停止连点
                let _ = manager.register(0x7B, 0); // F12 紧急停止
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
                        match event.virtual_key {
                            0x77 => {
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
                            }
                            0x7B => stop_click_impl(&state),
                            _ => {}
                        }
                    }
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("运行 Tauri 应用失败");
}
