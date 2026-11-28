//! 轻点命令行工具：无界面验证核心能力。
//!
//! 子命令：
//!   validate <脚本文件>           解析脚本并打印结果
//!   findcolor <图片> <#RRGGBB> [容差]
//!   findimage <屏幕图> <模板图> [阈值(0-1)]
//!   legacy <目录>                 读取旧版宏/设置
//!   export <宏.json>              把宏导出为脚本

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        print_usage();
        return ExitCode::from(2);
    };

    let result = match command {
        "validate" => validate(&args[1..]),
        "findcolor" => find_color(&args[1..]),
        "findimage" => find_image(&args[1..]),
        "legacy" => legacy(&args[1..]),
        "export" => export(&args[1..]),
        "help" | "--help" | "-h" => {
            print_usage();
            Ok(())
        }
        other => Err(format!("未知命令：{}", other)),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("错误：{}", error);
            ExitCode::from(1)
        }
    }
}

fn print_usage() {
    println!(
        "轻点 CLI\n\
         \n\
         用法：\n\
           qingdian-cli validate <脚本文件>\n\
           qingdian-cli findcolor <图片> <#RRGGBB> [容差=5]\n\
           qingdian-cli findimage <屏幕图> <模板图> [阈值=0.8]\n\
           qingdian-cli legacy <旧版Data目录>\n\
           qingdian-cli export <宏.json>"
    );
}

fn validate(args: &[String]) -> Result<(), String> {
    let path = args.first().ok_or("缺少脚本文件路径")?;
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let parsed = qingdian_core::parse(&text);
    if parsed.ok() {
        println!("语法正确：{} 个动作", parsed.actions.len());
        Ok(())
    } else {
        for error in &parsed.errors {
            println!("{}", error);
        }
        Err(format!("共 {} 个错误", parsed.errors.len()))
    }
}

fn load_rgba(path: &str) -> Result<qingdian_core::image::Image, String> {
    let decoded = image::open(path).map_err(|error| format!("读取 {} 失败：{}", path, error))?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(qingdian_core::image::Image::from_rgba(
        width as usize,
        height as usize,
        rgba.into_raw(),
    ))
}

fn find_color(args: &[String]) -> Result<(), String> {
    let image_path = args.first().ok_or("缺少图片路径")?;
    let color_text = args.get(1).ok_or("缺少颜色（如 #FF0000）")?;
    let tolerance = args
        .get(2)
        .map(|value| value.parse::<i32>().map_err(|_| "容差需要整数".to_string()))
        .transpose()?
        .unwrap_or(5);

    let hex = color_text.trim_start_matches('#');
    if hex.len() != 6 {
        return Err("颜色格式应为 #RRGGBB".to_string());
    }
    let target = (
        u8::from_str_radix(&hex[0..2], 16).map_err(|_| "颜色格式错误")?,
        u8::from_str_radix(&hex[2..4], 16).map_err(|_| "颜色格式错误")?,
        u8::from_str_radix(&hex[4..6], 16).map_err(|_| "颜色格式错误")?,
    );

    let image = load_rgba(image_path)?;
    let mut found = None;
    'outer: for y in 0..image.height {
        for x in 0..image.width {
            let index = (y * image.width + x) * 4;
            let pixel = (
                image.data[index] as i32,
                image.data[index + 1] as i32,
                image.data[index + 2] as i32,
            );
            if (pixel.0 - target.0 as i32).abs() <= tolerance
                && (pixel.1 - target.1 as i32).abs() <= tolerance
                && (pixel.2 - target.2 as i32).abs() <= tolerance
            {
                found = Some((x, y));
                break 'outer;
            }
        }
    }

    match found {
        Some((x, y)) => {
            println!("找到颜色 {} 于 ({}, {})", color_text, x, y);
            Ok(())
        }
        None => Err(format!("未找到颜色 {}", color_text)),
    }
}

fn find_image(args: &[String]) -> Result<(), String> {
    let screen_path = args.first().ok_or("缺少屏幕图片路径")?;
    let template_path = args.get(1).ok_or("缺少模板图片路径")?;
    let threshold = args
        .get(2)
        .map(|value| value.parse::<f64>().map_err(|_| "阈值需要 0-1 的小数".to_string()))
        .transpose()?
        .unwrap_or(0.8);

    let screen = load_rgba(screen_path)?;
    let template = load_rgba(template_path)?;
    match qingdian_core::image::find_image(&screen, None, &template, threshold) {
        Some(found) => {
            println!(
                "找到模板：中心 ({}, {})，相似度 {:.4}",
                found.x, found.y, found.score
            );
            Ok(())
        }
        None => Err(format!("未找到模板（阈值 {:.2}）", threshold)),
    }
}

fn legacy(args: &[String]) -> Result<(), String> {
    let directory = args.first().ok_or("缺少目录路径")?;
    let path = Path::new(directory);
    let settings_path = path.join("settings.json");
    if settings_path.exists() {
        let settings = qingdian_core::LegacySettings::load(&settings_path)?;
        println!(
            "设置：主题 {}｜语言 {}｜窗口 {}x{}｜间隔 {}ms",
            settings.theme,
            settings.language,
            settings.window_width,
            settings.window_height,
            settings.interval_ms()
        );
    }
    let (macros, errors) = qingdian_core::load_dir(path);
    println!("宏数量：{}", macros.len());
    for macro_info in &macros {
        println!(
            "- {}｜动作 {}｜循环 {}｜热键 {}",
            macro_info.name,
            macro_info.actions.len(),
            macro_info.loop_enabled,
            macro_info
                .hotkey
                .map(|hotkey| format!("0x{:02X}", hotkey.virtual_key))
                .unwrap_or_else(|| "无".to_string())
        );
    }
    if errors.is_empty() {
        Ok(())
    } else {
        for error in &errors {
            eprintln!("  ! {}", error);
        }
        Err(format!("{} 个读取错误", errors.len()))
    }
}

fn export(args: &[String]) -> Result<(), String> {
    let path = args.first().ok_or("缺少宏文件路径")?;
    let macro_info = qingdian_core::load_file(Path::new(path))?.ok_or("不是有效的宏文件")?;
    let mut actions = macro_info.actions.clone();
    actions.sort_by_key(|action| action.order);
    print!("{}", qingdian_core::export(&actions));
    Ok(())
}
