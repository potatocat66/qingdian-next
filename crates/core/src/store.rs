//! 宏存储：读写与旧版（qingdian v1.3.0）兼容的 `Data/*.json`。
//!
//! 旧版字段为 PascalCase，动作类型字段叫 `Type`；
//! 未建模字段在读取时忽略，写回时只写我们需要的最小集合（后续再补全）。

use crate::model::Macro;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 单个宏文件大小上限（与旧版一致 8 MB）。
pub const MAX_MACRO_BYTES: u64 = 8 * 1024 * 1024;

/// 读取目录下所有 `*.json` 宏；损坏文件跳过并记录错误。
pub fn load_dir(directory: &Path) -> (Vec<Macro>, Vec<String>) {
    let mut macros = Vec::new();
    let mut errors = Vec::new();

    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(_) => return (macros, errors),
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        if path.file_name().and_then(|name| name.to_str()) == Some("settings.json") {
            continue;
        }
        match load_file(&path) {
            Ok(Some(macro_info)) => macros.push(macro_info),
            Ok(None) => {}
            Err(error) => errors.push(format!("{}：{}", path.display(), error)),
        }
    }

    macros.sort_by(|a, b| a.name.cmp(&b.name));
    (macros, errors)
}

/// 读取单个宏文件；不是宏文件时返回 Ok(None)。
pub fn load_file(path: &Path) -> Result<Option<Macro>, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_MACRO_BYTES {
        return Err(format!("文件过大（{} 字节）", metadata.len()));
    }

    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut macro_info: Macro = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if macro_info.actions.is_empty() {
        return Ok(None);
    }
    if macro_info.name.trim().is_empty() {
        macro_info.name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("未命名")
            .to_string();
    }
    Ok(Some(macro_info))
}

/// 保存宏到文件（UTF-8 无 BOM、缩进 2）。
pub fn save_file(path: &Path, macro_info: &Macro) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(macro_info)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    fs::write(path, text)
}

/// 生成一个不冲突的宏文件路径（`名称_随机.json`）。
pub fn suggest_path(directory: &Path, name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|ch| if ch.is_alphanumeric() || ch == '-' || ch == '_' || !ch.is_ascii() { ch } else { '_' })
        .collect();
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    directory.join(format!("{}_{:x}.json", safe.trim(), seed & 0xFFFF_FFFF))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, ActionKind, Macro};

    fn sample_dir() -> PathBuf {
        // 沙箱环境可能禁止写用户 TEMP，统一放在工作区 target 下
        let base = std::env::current_dir().expect("cwd");
        let dir = base.join("target").join(format!(
            "test-tmp-store-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("创建临时目录");
        dir
    }

    #[test]
    fn parses_legacy_json() {
        // 旧版 qingdian 的宏格式
        let legacy = r##"{
            "Id": "abc",
            "Name": "20连点-左键50ms",
            "LoopEnabled": true,
            "LoopCount": 0,
            "LoopIntervalMs": 50,
            "ClickMode": "Single",
            "ClickIntervalMs": 100,
            "Actions": [
                { "Type": "MouseClick", "X": 960, "Y": 540, "Operation": "Click", "PositionMode": "Absolute" },
                { "Type": "Wait", "WaitSeconds": 0.5 },
                { "Type": "FindColor", "TargetColor": "#FF0000", "Tolerance": 10, "Operation": "MoveTo" }
            ]
        }"##;
        let macro_info: Macro = serde_json::from_str(legacy).expect("应能解析旧格式");
        assert_eq!(macro_info.name, "20连点-左键50ms");
        assert_eq!(macro_info.actions.len(), 3);
        assert_eq!(macro_info.actions[0].kind, ActionKind::MouseClick);
        assert_eq!(macro_info.actions[0].x, 960);
        assert_eq!(macro_info.actions[1].kind, ActionKind::Wait);
        assert!((macro_info.actions[1].wait_seconds - 0.5).abs() < 1e-9);
        assert_eq!(macro_info.actions[2].target_color, "#FF0000");
    }

    #[test]
    fn roundtrip_file() {
        let dir = sample_dir();
        let path = dir.join("测试宏.json");
        let mut macro_info = Macro {
            name: "测试宏".into(),
            loop_enabled: false,
            ..Macro::default()
        };
        let mut click = Action::new(ActionKind::MouseClick);
        click.x = 10;
        click.y = 20;
        macro_info.actions.push(click);

        save_file(&path, &macro_info).expect("保存成功");
        let loaded = load_file(&path).expect("读取成功").expect("是宏文件");
        assert_eq!(loaded.name, "测试宏");
        assert_eq!(loaded.actions.len(), 1);
        assert_eq!(loaded.actions[0].x, 10);
        assert_eq!(loaded.actions[0].y, 20);

        let (list, errors) = load_dir(&dir);
        assert!(errors.is_empty(), "{:?}", errors);
        assert_eq!(list.len(), 1);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn skips_non_macro_and_settings() {
        let dir = sample_dir();
        fs::write(dir.join("settings.json"), "{}").unwrap();
        fs::write(dir.join("empty.json"), r#"{"Name":"空","Actions":[]}"#).unwrap();
        let (list, errors) = load_dir(&dir);
        assert!(list.is_empty());
        assert!(errors.is_empty());
        fs::remove_dir_all(&dir).ok();
    }
}


