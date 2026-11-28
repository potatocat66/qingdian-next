#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ping, platform_info])
        .run(tauri::generate_context!())
        .expect("运行 Tauri 应用失败");
}
