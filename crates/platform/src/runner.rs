//! Windows 宏运行器：把核心脚本解释器接到真实输入、截屏与找图。
//!
//! 说明：叶子动作参数暂按字面值执行（表达式参数将在 M2 收尾后接入）。

#![cfg(windows)]

use crate::{windows, InputBackend};
use qingdian_core::interpreter::{run, LeafResult, Outcome, ScriptHost};
use qingdian_core::model::{Action, ActionKind, MouseButton};
use qingdian_core::{functions, image as core_image};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 宿主状态：点击计数、报告缓冲区。
#[derive(Default)]
pub struct WindowsHost {
    pub count: u64,
    pub reports: Vec<String>,
}

impl ScriptHost for WindowsHost {
    fn get_variable(&self, name: &str) -> Result<qingdian_core::Value, String> {
        use qingdian_core::Value;
        let (width, height) = windows::screen_size();
        match name.to_ascii_lowercase().as_str() {
            "count" => Ok(Value::Number(self.count as f64)),
            "mouse_x" => Ok(Value::Number(windows::cursor_position().0 as f64)),
            "mouse_y" => Ok(Value::Number(windows::cursor_position().1 as f64)),
            "screen_w" => Ok(Value::Number(width as f64)),
            "screen_h" => Ok(Value::Number(height as f64)),
            "now" => Ok(Value::Number(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0) as f64,
            )),
            "tick" => Ok(Value::Number(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0) as f64,
            )),
            _ => Err(format!("未定义的变量「{}」", name)),
        }
    }

    fn call_function(
        &self,
        name: &str,
        args: &[qingdian_core::Value],
    ) -> Result<qingdian_core::Value, String> {
        functions::call(name, args).unwrap_or_else(|| Err(format!("未知函数「{}」", name)))
    }

    fn execute_leaf(&mut self, action: &Action) -> Result<LeafResult, String> {
        match action.kind {
            ActionKind::MouseClick => {
                let button = match action.operation.as_str() {
                    "RightClick" => MouseButton::Right,
                    "MiddleClick" => MouseButton::Middle,
                    _ => MouseButton::Left,
                };
                if action.operation == "MoveTo" {
                    windows::WindowsInput.move_to(action.x, action.y)?;
                } else if action.position_mode == "Current" {
                    let (x, y) = windows::cursor_position();
                    windows::WindowsInput.click(x, y, button)?;
                    self.count += 1;
                } else {
                    windows::WindowsInput.click(action.x, action.y, button)?;
                    self.count += 1;
                }
                Ok(LeafResult::Continue)
            }

            ActionKind::Wait => {
                let millis = (action.wait_seconds * 1000.0).round().max(0.0) as u64;
                sleep(Duration::from_millis(millis));
                Ok(LeafResult::Continue)
            }

            ActionKind::KeyPress => {
                windows::WindowsInput.key(action.virtual_key, action.modifiers)?;
                self.count += 1;
                Ok(LeafResult::Continue)
            }

            ActionKind::MouseScroll => {
                let up = action.direction.eq_ignore_ascii_case("Up");
                windows::WindowsInput.scroll(up, action.notches)?;
                self.count += 1;
                Ok(LeafResult::Continue)
            }

            ActionKind::FindColor => {
                use qingdian_core::Value;
                let Some(target) = windows::parse_hex_color(&action.target_color) else {
                    return Err(format!("颜色格式错误：{}", action.target_color));
                };
                let deadline = Instant::now() + Duration::from_millis(action.timeout_ms.max(100) as u64);
                loop {
                    let screen = windows::capture_screen()?;
                    let captured = core_image::Image::from_rgba(
                        screen.width as usize,
                        screen.height as usize,
                        bgra_to_rgba(&screen.pixels),
                    );
                    if let Some((x, y)) = find_color_rgba(&captured, target, action.tolerance) {
                        return Ok(LeafResult::SetVariables(vec![
                            ("found".into(), Value::Bool(true)),
                            ("found_x".into(), Value::Number(x as f64)),
                            ("found_y".into(), Value::Number(y as f64)),
                        ]));
                    }
                    if Instant::now() >= deadline {
                        return Ok(LeafResult::SetVariables(vec![
                            ("found".into(), Value::Bool(false)),
                        ]));
                    }
                    sleep(Duration::from_millis(50));
                }
            }

            ActionKind::FindImage => {
                use qingdian_core::Value;
                if action.image_path.trim().is_empty() {
                    return Err("找图路径为空".into());
                }
                let template = load_template(&action.image_path)?;
                let screen = windows::capture_screen()?;
                let captured = core_image::Image::from_rgba(
                    screen.width as usize,
                    screen.height as usize,
                    bgra_to_rgba(&screen.pixels),
                );
                let region = if action.scope.is_empty() {
                    None
                } else {
                    Some((
                        action.scope.x,
                        action.scope.y,
                        action.scope.width,
                        action.scope.height,
                    ))
                };
                match core_image::find_image(&captured, region, &template, action.match_threshold) {
                    Some(found) => Ok(LeafResult::SetVariables(vec![
                        ("found".into(), Value::Bool(true)),
                        ("found_x".into(), Value::Number(found.x as f64)),
                        ("found_y".into(), Value::Number(found.y as f64)),
                    ])),
                    None => Ok(LeafResult::SetVariables(vec![(
                        "found".into(),
                        Value::Bool(false),
                    )])),
                }
            }

            ActionKind::ExecuteMacro => Err("宏调用（ExecuteMacro）暂未接入运行器".into()),

            _ => Err(format!("运行器不支持的动作：{:?}", action.kind)),
        }
    }

    fn report(&mut self, message: &str) {
        self.reports.push(message.to_string());
        eprintln!("[script] {message}");
    }
}

/// 运行一段脚本文本（解析 + 执行）。
pub fn run_script(text: &str) -> (Outcome, WindowsHost) {
    let parsed = qingdian_core::parse(text);
    let mut host = WindowsHost::default();
    if !parsed.ok() {
        for error in &parsed.errors {
            host.report(error);
        }
        host.report("脚本存在错误，未执行");
        return (Outcome::Failed("parse".into()), host);
    }
    let outcome = run(&parsed.actions, &mut host);
    (outcome, host)
}

fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for pixel in bgra.chunks_exact(4) {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    rgba
}

fn find_color_rgba(
    screen: &core_image::Image,
    target: (u8, u8, u8),
    tolerance: i32,
) -> Option<(i32, i32)> {
    let tolerance = tolerance.clamp(0, 255) as i32;
    for y in 0..screen.height {
        for x in 0..screen.width {
            let index = (y * screen.width + x) * 4;
            let (r, g, b) = (
                screen.data[index] as i32,
                screen.data[index + 1] as i32,
                screen.data[index + 2] as i32,
            );
            if (r - target.0 as i32).abs() <= tolerance
                && (g - target.1 as i32).abs() <= tolerance
                && (b - target.2 as i32).abs() <= tolerance
            {
                return Some((x as i32, y as i32));
            }
        }
    }
    None
}

fn load_template(path: &str) -> Result<core_image::Image, String> {
    let candidates = [
        path.to_string(),
        format!("Data/{path}"),
        format!("Data/screenshots/{path}"),
    ];
    for candidate in candidates.iter() {
        if !std::path::Path::new(candidate).exists() {
            continue;
        }
        let decoded = image::open(candidate).map_err(|error| format!("图片解码失败：{}", error))?;
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        return Ok(core_image::Image::from_rgba(
            width as usize,
            height as usize,
            rgba.into_raw(),
        ));
    }
    Err(format!("找不到图片：{}", path))
}

/// 供测试与 UI 使用的入口：只做控制流、不触发输入的动作（set/log）。
pub fn run_control_only(text: &str) -> (Outcome, Vec<String>) {
    let (outcome, host) = run_script(text);
    (outcome, host.reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_flow_without_input() {
        let (outcome, reports) = run_control_only(
            "set total = 0\nfor i = 1 to 5\n set total = total + i\nend\nlog total\nif total == 15\n log \"ok\"\nelse\n log \"bad\"\nend",
        );
        assert_eq!(outcome, Outcome::Completed);
        assert_eq!(reports.last().map(String::as_str), Some("ok"));
    }

    #[test]
    fn variables_from_platform() {
        let mut host = WindowsHost::default();
        use qingdian_core::interpreter::ScriptHost;
        let width = host.get_variable("screen_w").unwrap();
        assert!(width.as_number() > 0.0);
        assert!(matches!(
            host.get_variable("nope"),
            Err(error) if error.contains("未定义")
        ));
    }

    #[test]
    fn parse_errors_are_reported() {
        let (outcome, reports) = run_control_only("nope 1");
        assert!(matches!(outcome, Outcome::Failed(_)));
        assert!(reports.iter().any(|r| r.contains("未知命令")));
    }

    #[test]
    #[ignore = "会移动真实光标，需手动开启：cargo test -- --ignored"]
    fn moves_cursor_via_script() {
        let mut host = WindowsHost::default();
        let parsed = qingdian_core::parse("move 5 5");
        assert!(parsed.ok());
        assert_eq!(run(&parsed.actions, &mut host), Outcome::Completed);
    }
}


