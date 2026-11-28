//! 旧版数据兼容性检查工具：
//! `cargo run -p qingdian-core --example legacy_check -- <宏目录>`

use std::path::PathBuf;

fn main() {
    let directory = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("Data"));

    println!("目录：{}", directory.display());
    let (macros, errors) = qingdian_core::load_dir(&directory);

    let settings_path = directory.join("settings.json");
    if settings_path.exists() {
        match qingdian_core::LegacySettings::load(&settings_path) {
            Ok(settings) => {
                println!(
                    "设置：主题 {}｜语言 {}｜窗口 {}x{}（{},{}）｜间隔 {}ms｜限次 {}｜热键 F8=0x{:02X} F9=0x{:02X} F12=0x{:02X}",
                    settings.theme,
                    settings.language,
                    settings.window_width,
                    settings.window_height,
                    settings.window_x,
                    settings.window_y,
                    settings.interval_ms(),
                    settings.click_limit,
                    settings.click_hotkey,
                    settings.macro_hotkey,
                    settings.emergency_hotkey
                );
            }
            Err(error) => println!("设置读取失败：{}", error),
        }
    }

    println!("宏数量：{}", macros.len());
    let mut total_actions = 0usize;
    for macro_info in &macros {
        total_actions += macro_info.actions.len();
        let hotkey = macro_info
            .hotkey
            .map(|hotkey| format!("0x{:02X}(mod={})", hotkey.virtual_key, hotkey.modifiers))
            .unwrap_or_else(|| "无".to_string());
        println!(
            "- {}｜动作 {}｜循环 {}（{} 次 / {}ms）｜热键 {}｜点击模式 {} @ {}ms",
            macro_info.name,
            macro_info.actions.len(),
            macro_info.loop_enabled,
            macro_info.loop_count,
            macro_info.loop_interval_ms,
            hotkey,
            if macro_info.click_mode.is_empty() {
                "?"
            } else {
                macro_info.click_mode.as_str()
            },
            macro_info.click_interval_ms
        );
        for (index, action) in macro_info.actions.iter().take(5).enumerate() {
            println!("    [{}] {:?} - {}", index, action.kind, action.describe());
        }
        if macro_info.actions.len() > 5 {
            println!("    …（其余 {} 个动作）", macro_info.actions.len() - 5);
        }
    }

    println!("总动作数：{}", total_actions);
    if errors.is_empty() {
        println!("读取错误：0");
    } else {
        println!("读取错误：{}", errors.len());
        for error in &errors {
            println!("  ! {}", error);
        }
        std::process::exit(1);
    }
}

