//! 文字脚本 DSL：解析成动作序列，或把动作导出成脚本。
//!
//! 关键字中英双语；块用 `end` 结束；支持注释 `#` 与 `//`。

use crate::expression;
use crate::model::{Action, ActionKind, NotFound};
use std::fmt::Write as _;

const MAX_ACTIONS: usize = 20_000;
const MAX_DEPTH: usize = 16;
const MAX_SCRIPT_CHARS: usize = 200_000;

#[derive(Debug, Default)]
pub struct ParseResult {
    pub actions: Vec<Action>,
    pub errors: Vec<String>,
}

impl ParseResult {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

struct Line {
    number: usize,
    text: String,
}

enum BlockEnd {
    Eof,
    End,
    Elif,
    Else,
}

/// 解析脚本；错误带行号。
pub fn parse(text: &str) -> ParseResult {
    // 兼容带 BOM 的脚本文件（Windows 记事本/PowerShell 默认会写 BOM）
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut result = ParseResult::default();
    if text.chars().count() > MAX_SCRIPT_CHARS {
        result
            .errors
            .push(format!("脚本过大（上限 {} 字符）", MAX_SCRIPT_CHARS));
        return result;
    }

    let mut lines = Vec::new();
    for (index, raw) in text.replace("\r\n", "\n").replace('\r', "\n").split('\n').enumerate() {
        let stripped = strip_comment(raw).trim().to_string();
        if stripped.is_empty() {
            continue;
        }
        lines.push(Line {
            number: index + 1,
            text: stripped,
        });
    }

    let mut position = 0;
    let end = compile_block(&lines, &mut position, 0, 0, &mut result.actions, &mut result.errors);
    match end {
        BlockEnd::Elif | BlockEnd::Else => {
            result.errors.push("多余的 elif/else（没有对应的 if）".to_string());
        }
        BlockEnd::End => {
            result.errors.push("多余的 end（没有对应的块）".to_string());
        }
        BlockEnd::Eof => {}
    }

    if result.actions.len() > MAX_ACTIONS {
        result.errors.push(format!("动作数量超过上限 {}", MAX_ACTIONS));
    }
    for (index, action) in result.actions.iter_mut().enumerate() {
        action.order = index as i32;
    }
    result
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'#' {
            // `#RRGGBB` 是颜色而不是注释
            let hex_color = index + 7 <= bytes.len()
                && bytes[index + 1..index + 7]
                    .iter()
                    .all(|b| b.is_ascii_hexdigit());
            if !hex_color {
                return &line[..index];
            }
            index += 1;
            continue;
        }
        if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
            return &line[..index];
        }
        index += 1;
    }
    line
}

fn compile_block(
    lines: &[Line],
    position: &mut usize,
    depth: usize,
    loop_depth: usize,
    output: &mut Vec<Action>,
    errors: &mut Vec<String>,
) -> BlockEnd {
    while *position < lines.len() {
        let line = &lines[*position];
        let (head, rest) = split_head(&line.text);
        let keyword = head.to_lowercase();

        match keyword.as_str() {
            "end" | "结束" => {
                *position += 1;
                return BlockEnd::End;
            }
            "elif" | "否则如果" => return BlockEnd::Elif,
            "else" | "否则" => return BlockEnd::Else,
            _ => {}
        }

        if depth >= MAX_DEPTH {
            errors.push(format!("第 {} 行：嵌套层级超过 {}", line.number, MAX_DEPTH));
            *position += 1;
            continue;
        }

        match keyword.as_str() {
            "wait" | "等待" => {
                let expr = rest.trim();
                if check_expr(expr, line, errors) {
                    let mut action = Action::new(ActionKind::Wait);
                    action.param_a = expr.to_string();
                    action.wait_seconds = literal_number(expr).unwrap_or(0.0);
                    output.push(action);
                }
                *position += 1;
            }

            "click" | "点击" => {
                *position += 1;
                let mut args = split_args(&rest);
                let mut action = Action::new(ActionKind::MouseClick);
                action.operation = "Click".into();
                action.position_mode = "Current".into();

                if args.len() >= 2 && !is_button(&args[0]) && !is_button(&args[1]) {
                    action.param_a = args[0].clone();
                    action.param_b = args[1].clone();
                    action.position_mode = "Absolute".into();
                    if let Some(x) = literal_number(&args[0]) {
                        action.x = x.round() as i32;
                    }
                    if let Some(y) = literal_number(&args[1]) {
                        action.y = y.round() as i32;
                    }
                    args.drain(0..2);
                }

                if let Some(button) = args.first().and_then(|token| parse_button(token)) {
                    action.operation = button.to_string();
                } else if !args.is_empty() {
                    errors.push(format!("第 {} 行：未知的鼠标键 {}", line.number, args[0]));
                    continue;
                }
                output.push(action);
            }

            "move" | "移动" => {
                *position += 1;
                let args = split_args(&rest);
                if args.len() < 2 {
                    errors.push(format!("第 {} 行：move 需要 x y 两个坐标", line.number));
                    continue;
                }
                let mut action = Action::new(ActionKind::MouseClick);
                action.operation = "MoveTo".into();
                action.position_mode = "Absolute".into();
                action.param_a = args[0].clone();
                action.param_b = args[1].clone();
                if let Some(x) = literal_number(&args[0]) {
                    action.x = x.round() as i32;
                }
                if let Some(y) = literal_number(&args[1]) {
                    action.y = y.round() as i32;
                }
                output.push(action);
            }

            "key" | "按键" => {
                *position += 1;
                if let Some((virtual_key, modifiers)) = parse_key_combo(rest.trim()) {
                    let mut action = Action::new(ActionKind::KeyPress);
                    action.virtual_key = virtual_key;
                    action.modifiers = modifiers;
                    output.push(action);
                } else {
                    errors.push(format!("第 {} 行：无法识别的按键「{}」", line.number, rest.trim()));
                }
            }

            "scroll" | "滚轮" => {
                *position += 1;
                let args = split_args(&rest);
                let direction = args.first().map(|s| s.to_lowercase()).unwrap_or_else(|| "down".into());
                let up = matches!(direction.as_str(), "up" | "上" | "↑");
                let down = matches!(direction.as_str(), "down" | "下" | "↓");
                if !up && !down {
                    errors.push(format!("第 {} 行：滚轮方向只能是 up/down（上/下）", line.number));
                    continue;
                }
                let count_expr = args.get(1).cloned().unwrap_or_else(|| "1".into());
                if !check_expr(&count_expr, line, errors) {
                    continue;
                }
                let mut action = Action::new(ActionKind::MouseScroll);
                action.direction = if up { "Up".into() } else { "Down".into() };
                action.param_c = count_expr.clone();
                action.notches = literal_number(&count_expr)
                    .map(|n| n.round().clamp(1.0, 100.0) as i32)
                    .unwrap_or(1);
                output.push(action);
            }

            "log" | "日志" | "print" => {
                *position += 1;
                let expr = rest.trim();
                if check_expr(expr, line, errors) {
                    let mut action = Action::new(ActionKind::Log);
                    action.expression = expr.to_string();
                    output.push(action);
                }
            }

            "set" | "设置" | "var" | "变量" => {
                *position += 1;
                if let Some(action) = parse_assignment(&rest, line, errors) {
                    output.push(action);
                }
            }

            "findcolor" | "找色" => {
                *position += 1;
                let args = split_args(&rest);
                let color = args.first().map(|s| unquote(s)).unwrap_or_default();
                if !is_hex_color(&color) {
                    errors.push(format!("第 {} 行：findcolor 需要颜色，如 #FF0000", line.number));
                    continue;
                }
                let mut action = Action::new(ActionKind::FindColor);
                action.target_color = color;
                action.tolerance = args
                    .get(1)
                    .and_then(|s| s.parse().ok())
                    .map(|v: i32| v.clamp(0, 255))
                    .unwrap_or(5);
                action.timeout_ms = args
                    .get(2)
                    .and_then(|s| s.parse().ok())
                    .map(|v: i32| v.clamp(50, 60_000))
                    .unwrap_or(1000);
                action.operation = "None".into();
                action.not_found = NotFound::SkipStep;
                output.push(action);
            }

            "findimage" | "找图" => {
                *position += 1;
                let args = split_args(&rest);
                let path = args.first().map(|s| unquote(s)).unwrap_or_default();
                if path.is_empty() {
                    errors.push(format!("第 {} 行：findimage 需要图片路径", line.number));
                    continue;
                }
                let mut action = Action::new(ActionKind::FindImage);
                action.image_path = path;
                action.match_threshold = args
                    .get(1)
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.clamp(0.1, 1.0))
                    .unwrap_or(0.8);
                action.operation = "None".into();
                action.not_found = NotFound::SkipStep;
                output.push(action);
            }

            "if" | "如果" => {
                *position += 1;
                let expr = rest.trim();
                if !check_expr(expr, line, errors) {
                    continue;
                }
                let mut action = Action::new(ActionKind::If);
                action.expression = expr.to_string();
                output.push(action);

                let mut branch = compile_block(lines, position, depth + 1, loop_depth, output, errors);
                while matches!(branch, BlockEnd::Elif) {
                    let branch_line = &lines[*position];
                    let (_, branch_rest) = split_head(&branch_line.text);
                    if !check_expr(branch_rest.trim(), branch_line, errors) {
                        *position += 1;
                        break;
                    }
                    let mut elseif = Action::new(ActionKind::ElseIf);
                    elseif.expression = branch_rest.trim().to_string();
                    output.push(elseif);
                    *position += 1;
                    branch = compile_block(lines, position, depth + 1, loop_depth, output, errors);
                }
                if matches!(branch, BlockEnd::Else) {
                    output.push(Action::new(ActionKind::Else));
                    *position += 1;
                    branch = compile_block(lines, position, depth + 1, loop_depth, output, errors);
                }
                if matches!(branch, BlockEnd::End) {
                    output.push(Action::new(ActionKind::EndBlock));
                } else {
                    errors.push(format!("第 {} 行：if 缺少对应的 end", line.number));
                }
            }

            "while" | "当" => {
                *position += 1;
                let expr = rest.trim();
                if !check_expr(expr, line, errors) {
                    continue;
                }
                let mut action = Action::new(ActionKind::While);
                action.expression = expr.to_string();
                output.push(action);
                let branch = compile_block(lines, position, depth + 1, loop_depth + 1, output, errors);
                if matches!(branch, BlockEnd::End) {
                    output.push(Action::new(ActionKind::EndBlock));
                } else {
                    errors.push(format!("第 {} 行：while 缺少对应的 end", line.number));
                }
            }

            "loop" | "循环" => {
                *position += 1;
                let expr = rest.trim();
                if !check_expr(expr, line, errors) {
                    continue;
                }
                if let Some(value) = literal_number(expr) {
                    if !(0.0..=10_000_000.0).contains(&value) {
                        errors.push(format!("第 {} 行：loop 次数必须在 0 ~ 10000000 之间", line.number));
                        continue;
                    }
                }
                let mut action = Action::new(ActionKind::Loop);
                action.expression = expr.to_string();
                output.push(action);
                let branch = compile_block(lines, position, depth + 1, loop_depth + 1, output, errors);
                if matches!(branch, BlockEnd::End) {
                    output.push(Action::new(ActionKind::EndBlock));
                } else {
                    errors.push(format!("第 {} 行：loop 缺少对应的 end", line.number));
                }
            }

            "for" | "对于" => {
                *position += 1;
                if let Some(action) = parse_for(&rest, line, errors) {
                    output.push(action);
                    let branch = compile_block(lines, position, depth + 1, loop_depth + 1, output, errors);
                    if matches!(branch, BlockEnd::End) {
                        output.push(Action::new(ActionKind::EndBlock));
                    } else {
                        errors.push(format!("第 {} 行：for 缺少对应的 end", line.number));
                    }
                }
            }

            "break" | "跳出" => {
                *position += 1;
                if loop_depth == 0 {
                    errors.push(format!("第 {} 行：break 只能用在循环里", line.number));
                } else {
                    output.push(Action::new(ActionKind::Break));
                }
            }

            "continue" | "继续" => {
                *position += 1;
                if loop_depth == 0 {
                    errors.push(format!("第 {} 行：continue 只能用在循环里", line.number));
                } else {
                    output.push(Action::new(ActionKind::Continue));
                }
            }

            _ => {
                errors.push(format!("第 {} 行：未知命令「{}」", line.number, head));
                *position += 1;
            }
        }
    }
    BlockEnd::Eof
}

fn parse_assignment(rest: &str, line: &Line, errors: &mut Vec<String>) -> Option<Action> {
    for op in ["+=", "-=", "*=", "/=", "%="] {
        if let Some(at) = rest.find(op) {
            if at == 0 {
                continue;
            }
            let name = rest[..at].trim().to_string();
            let rhs = rest[at + 2..].trim().to_string();
            if !is_valid_name(&name) {
                errors.push(format!("第 {} 行：变量名无效「{}」", line.number, name));
                return None;
            }
            if !check_expr(&rhs, line, errors) {
                return None;
            }
            let expression = format!("{} {} ({})", name, &op[..1], rhs);
            let mut action = Action::new(ActionKind::SetVariable);
            action.var_name = name;
            action.expression = expression;
            return Some(action);
        }
    }

    let at = rest.find('=')?;
    if at == 0 {
        errors.push(format!("第 {} 行：set 需要「变量名 = 表达式」", line.number));
        return None;
    }
    let name = rest[..at].trim().to_string();
    let value = rest[at + 1..].trim().to_string();
    if !is_valid_name(&name) {
        errors.push(format!("第 {} 行：变量名无效「{}」", line.number, name));
        return None;
    }
    if !check_expr(&value, line, errors) {
        return None;
    }
    let mut action = Action::new(ActionKind::SetVariable);
    action.var_name = name;
    action.expression = value;
    Some(action)
}

fn parse_for(rest: &str, line: &Line, errors: &mut Vec<String>) -> Option<Action> {
    let at = rest.find('=')?;
    let name = rest[..at].trim().to_string();
    if !is_valid_name(&name) {
        errors.push(format!("第 {} 行：for 变量名无效「{}」", line.number, name));
        return None;
    }
    let body = rest[at + 1..].trim();
    let (split, down, word_len) = if let Some(index) = find_word(body, "downto") {
        (index, true, 6)
    } else if let Some(index) = find_word(body, "to") {
        (index, false, 2)
    } else {
        errors.push(format!("第 {} 行：for 缺少 to/downto", line.number));
        return None;
    };

    let start = body[..split].trim().to_string();
    let mut tail = body[split + word_len..].trim().to_string();
    let mut step = if down { "-1".to_string() } else { "1".to_string() };
    if let Some(index) = find_word(&tail, "step") {
        let explicit = tail[index + 4..].trim().to_string();
        tail = tail[..index].trim().to_string();
        step = if down {
            format!("(0 - ({}))", explicit)
        } else {
            explicit
        };
        if !check_expr(&step, line, errors) {
            return None;
        }
    }
    if !check_expr(&start, line, errors) || !check_expr(&tail, line, errors) {
        return None;
    }

    let mut action = Action::new(ActionKind::For);
    action.var_name = name;
    action.param_a = start;
    action.param_b = tail;
    action.param_c = step;
    Some(action)
}

fn find_word(text: &str, word: &str) -> Option<usize> {
    let lower = text.to_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(word) {
        let index = from + found;
        let before_ok = index == 0 || text.as_bytes()[index - 1].is_ascii_whitespace();
        let after = index + word.len();
        let after_ok = after >= text.len()
            || text.as_bytes()[after].is_ascii_whitespace()
            || text.as_bytes()[after] == b'(';
        if before_ok && after_ok {
            return Some(index);
        }
        from = index + 1;
    }
    None
}

fn check_expr(expr: &str, line: &Line, errors: &mut Vec<String>) -> bool {
    if expr.trim().is_empty() {
        errors.push(format!("第 {} 行：缺少表达式", line.number));
        return false;
    }
    if let Err(error) = expression::parse(expr) {
        errors.push(format!("第 {} 行：表达式错误（{}）", line.number, error));
        return false;
    }
    true
}

fn split_head(text: &str) -> (String, String) {
    match text.find(char::is_whitespace) {
        Some(index) => (text[..index].to_string(), text[index + 1..].trim().to_string()),
        None => (text.to_string(), String::new()),
    }
}

fn is_valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || !c.is_ascii())
}

fn is_hex_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn is_button(token: &str) -> bool {
    parse_button(token).is_some()
}

fn parse_button(token: &str) -> Option<&'static str> {
    match token.to_lowercase().as_str() {
        "left" | "l" | "左" => Some("Click"),
        "right" | "r" | "右" => Some("RightClick"),
        "middle" | "m" | "中" => Some("MiddleClick"),
        _ => None,
    }
}

fn unquote(text: &str) -> String {
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && (bytes[0] == b'"' || bytes[0] == b'\'') && bytes[bytes.len() - 1] == bytes[0] {
        text[1..text.len() - 1].to_string()
    } else {
        text.to_string()
    }
}

fn literal_number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok()
}

/// 按空格切分参数，但保留引号与括号内的内容。
pub fn split_args(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;

    for ch in text.chars() {
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                current.push(ch);
            }
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = (depth - 1).max(0);
                current.push(ch);
            }
            ' ' | '\t' if depth == 0 => {
                if !current.is_empty() {
                    result.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

fn named_keys() -> &'static [(&'static str, u32)] {
    &[
        ("space", 0x20), ("空格", 0x20),
        ("enter", 0x0D), ("return", 0x0D), ("回车", 0x0D),
        ("tab", 0x09), ("制表", 0x09),
        ("esc", 0x1B), ("escape", 0x1B), ("退出", 0x1B),
        ("backspace", 0x08), ("退格", 0x08),
        ("delete", 0x2E), ("del", 0x2E), ("删除", 0x2E),
        ("insert", 0x2D), ("ins", 0x2D), ("插入", 0x2D),
        ("home", 0x24), ("end", 0x23),
        ("pageup", 0x21), ("pgup", 0x21),
        ("pagedown", 0x22), ("pgdn", 0x22),
        ("up", 0x26), ("上", 0x26),
        ("down", 0x28), ("下", 0x28),
        ("left", 0x25), ("左", 0x25),
        ("right", 0x27), ("右", 0x27),
        ("pause", 0x13), ("capslock", 0x14), ("numlock", 0x90), ("scrolllock", 0x91),
        ("printscreen", 0x2C), ("win", 0x5B),
    ]
}

/// 解析 `ctrl+shift+s` / `空格` / `0x41` / `F8`。
pub fn parse_key_combo(text: &str) -> Option<(u32, u32)> {
    let parts: Vec<&str> = text.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut modifiers = 0u32;
    for part in &parts[..parts.len() - 1] {
        match part.to_lowercase().as_str() {
            "ctrl" | "control" | "控制" => modifiers |= 2,
            "alt" | "换挡" => modifiers |= 1,
            "shift" | "上档" => modifiers |= 4,
            _ => return None,
        }
    }

    let key = parts[parts.len() - 1];
    if let Some(hex) = key.strip_prefix("0x").or_else(|| key.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok().map(|vk| (vk, modifiers));
    }
    if let Some((_, vk)) = named_keys().iter().find(|(name, _)| name.eq_ignore_ascii_case(key)) {
        return Some((*vk, modifiers));
    }
    let chars: Vec<char> = key.chars().collect();
    if chars.len() == 1 {
        let ch = chars[0].to_ascii_uppercase();
        if ch.is_ascii_alphanumeric() {
            return Some((ch as u32, modifiers));
        }
    }
    let lower = key.to_ascii_lowercase();
    if (2..=3).contains(&lower.len()) && lower.starts_with('f') {
        if let Ok(number) = lower[1..].parse::<u32>() {
            if (1..=24).contains(&number) {
                return Some((0x70 + number - 1, modifiers));
            }
        }
    }
    None
}

fn combo_text(modifiers: u32, virtual_key: u32) -> String {
    let mut parts: Vec<String> = Vec::new();
    if modifiers & 2 != 0 {
        parts.push("ctrl".into());
    }
    if modifiers & 1 != 0 {
        parts.push("alt".into());
    }
    if modifiers & 4 != 0 {
        parts.push("shift".into());
    }
    let name = if (0x41..=0x5A).contains(&virtual_key) || (0x30..=0x39).contains(&virtual_key) {
        ((virtual_key as u8) as char).to_string()
    } else if (0x70..=0x87).contains(&virtual_key) {
        format!("F{}", virtual_key - 0x6F)
    } else if let Some((name, _)) = named_keys().iter().find(|(_, vk)| *vk == virtual_key) {
        (*name).to_string()
    } else {
        format!("0x{:02X}", virtual_key)
    };
    parts.push(name);
    parts.join("+")
}

/// 把动作导出为脚本（缩进保留块结构）。
pub fn export(actions: &[Action]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# 轻点脚本 v2 · 支持 wait click move key scroll log set if/elif/else end while for loop break continue findcolor findimage"
    );
    let mut indent = 0usize;

    for action in actions {
        if matches!(
            action.kind,
            ActionKind::EndBlock | ActionKind::ElseIf | ActionKind::Else
        ) {
            indent = indent.saturating_sub(1);
        }
        let pad = "  ".repeat(indent);

        match action.kind {
            ActionKind::Wait => {
                let value = if action.param_a.is_empty() {
                    crate::script::format_number(action.wait_seconds)
                } else {
                    action.param_a.clone()
                };
                let _ = writeln!(out, "{}wait {}", pad, value);
            }
            ActionKind::MouseClick if action.operation == "MoveTo" => {
                let x = if action.param_a.is_empty() {
                    action.x.to_string()
                } else {
                    action.param_a.clone()
                };
                let y = if action.param_b.is_empty() {
                    action.y.to_string()
                } else {
                    action.param_b.clone()
                };
                let _ = writeln!(out, "{}move {} {}", pad, x, y);
            }
            ActionKind::MouseClick => {
                let button = match action.operation.as_str() {
                    "RightClick" => "right",
                    "MiddleClick" => "middle",
                    _ => "left",
                };
                if action.position_mode == "Current" && action.param_a.is_empty() {
                    let _ = writeln!(out, "{}click {}", pad, button);
                } else {
                    let x = if action.param_a.is_empty() {
                        action.x.to_string()
                    } else {
                        action.param_a.clone()
                    };
                    let y = if action.param_b.is_empty() {
                        action.y.to_string()
                    } else {
                        action.param_b.clone()
                    };
                    let _ = writeln!(out, "{}click {} {} {}", pad, x, y, button);
                }
            }
            ActionKind::KeyPress => {
                let _ = writeln!(
                    out,
                    "{}key {}",
                    pad,
                    combo_text(action.modifiers, action.virtual_key)
                );
            }
            ActionKind::MouseScroll => {
                let direction = if action.direction.eq_ignore_ascii_case("Up") {
                    "up"
                } else {
                    "down"
                };
                let count = if action.param_c.is_empty() {
                    action.notches.to_string()
                } else {
                    action.param_c.clone()
                };
                let _ = writeln!(out, "{}scroll {} {}", pad, direction, count);
            }
            ActionKind::FindColor => {
                let _ = writeln!(
                    out,
                    "{}findcolor {} {} {}",
                    pad, action.target_color, action.tolerance, action.timeout_ms
                );
            }
            ActionKind::FindImage => {
                let _ = writeln!(
                    out,
                    "{}findimage \"{}\" {:.2}",
                    pad, action.image_path, action.match_threshold
                );
            }
            ActionKind::SetVariable => {
                let _ = writeln!(out, "{}set {} = {}", pad, action.var_name, action.expression);
            }
            ActionKind::Log => {
                let _ = writeln!(out, "{}log {}", pad, action.expression);
            }
            ActionKind::If => {
                let _ = writeln!(out, "{}if {}", pad, action.expression);
                indent += 1;
            }
            ActionKind::ElseIf => {
                let _ = writeln!(out, "{}elif {}", pad, action.expression);
                indent += 1;
            }
            ActionKind::Else => {
                let _ = writeln!(out, "{}else", pad);
                indent += 1;
            }
            ActionKind::While => {
                let _ = writeln!(out, "{}while {}", pad, action.expression);
                indent += 1;
            }
            ActionKind::Loop => {
                let _ = writeln!(out, "{}loop {}", pad, action.expression);
                indent += 1;
            }
            ActionKind::For => {
                let step = if action.param_c.is_empty() || action.param_c == "1" {
                    String::new()
                } else {
                    format!(" step {}", action.param_c)
                };
                let _ = writeln!(
                    out,
                    "{}for {} = {} to {}{}",
                    pad, action.var_name, action.param_a, action.param_b, step
                );
                indent += 1;
            }
            ActionKind::Break => {
                let _ = writeln!(out, "{}break", pad);
            }
            ActionKind::Continue => {
                let _ = writeln!(out, "{}continue", pad);
            }
            ActionKind::EndBlock => {
                let _ = writeln!(out, "{}end", pad);
            }
            _ => {
                let _ = writeln!(out, "{}# 无法用脚本表达的动作：{:?}", pad, action.kind);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_script() {
        let result = parse(
            "# 注释\nwait 0.5\nclick 100 200 left\nkey ctrl+shift+s\nloop 2\n scroll up 1\nend",
        );
        assert!(result.ok(), "{:?}", result.errors);
        assert_eq!(result.actions.len(), 6);
        assert_eq!(result.actions[0].kind, ActionKind::Wait);
        assert_eq!(result.actions[1].kind, ActionKind::MouseClick);
        assert_eq!(result.actions[1].x, 100);
        assert_eq!(result.actions[2].virtual_key, 0x53);
        assert_eq!(result.actions[2].modifiers, 6);
        assert_eq!(result.actions[3].kind, ActionKind::Loop);
        assert_eq!(result.actions[5].kind, ActionKind::EndBlock);
    }

    #[test]
    fn click_variants() {
        let bare = parse("click");
        assert!(bare.ok());
        assert_eq!(bare.actions[0].position_mode, "Current");

        let move_result = parse("move 10 20");
        assert!(move_result.ok());
        assert_eq!(move_result.actions[0].operation, "MoveTo");
        assert_eq!(move_result.actions[0].x, 10);
    }

    #[test]
    fn chinese_keywords() {
        let result = parse("等待 1\n点击 5 6 右\n滚轮 上 2\n循环 2\n按键 空格\n结束");
        assert!(result.ok(), "{:?}", result.errors);
        assert_eq!(result.actions.len(), 6);
        assert_eq!(result.actions[1].operation, "RightClick");
    }

    #[test]
    fn errors_have_line_numbers() {
        let unknown = parse("wait 0.5\nnope 1");
        assert!(!unknown.ok());
        assert!(unknown.errors.iter().any(|e| e.contains("第 2 行")));

        let unclosed = parse("loop 3\nwait 1");
        assert!(!unclosed.ok());
        assert!(unclosed.errors.iter().any(|e| e.contains("缺少")));

        assert!(!parse("break").ok());
    }

    #[test]
    fn control_flow_and_find() {
        let result = parse(
            "set total = 0\nfor i = 1 to 5\n set total = total + i\nend\nif total == 15\n log \"ok\"\nelse\n log \"bad\"\nend\nfindcolor #FF0000 10 2000\nfindimage \"Data/a.png\" 0.9",
        );
        assert!(result.ok(), "{:?}", result.errors);
        assert!(result.actions.iter().any(|a| a.kind == ActionKind::For));
        assert!(result
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::FindColor && a.operation == "None"));
        assert!(result
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::FindImage && (a.match_threshold - 0.9).abs() < 1e-9));
    }

    #[test]
    fn export_roundtrip() {
        let result = parse(
            "set x = 1\nif x == 1\n click 10 20 left\nelse\n log \"no\"\nend\nwhile x < 3\n set x = x + 1\nend",
        );
        assert!(result.ok());
        let text = export(&result.actions);
        let back = parse(&text);
        assert!(back.ok(), "{:?}", back.errors);
        assert_eq!(back.actions.len(), result.actions.len());
    }

    #[test]
    fn bom_is_ignored() {
        let result = parse("\u{FEFF}wait 0.1\nlog 1");
        assert!(result.ok(), "{:?}", result.errors);
        assert_eq!(result.actions.len(), 2);
    }

    #[test]
    fn key_combos() {
        assert_eq!(parse_key_combo("f8"), Some((0x77, 0)));
        assert_eq!(parse_key_combo("ctrl+a"), Some((0x41, 2)));
        assert_eq!(parse_key_combo("0x41"), Some((0x41, 0)));
        assert_eq!(parse_key_combo("空格"), Some((0x20, 0)));
        assert_eq!(parse_key_combo("ctrl+nosuch"), None);
    }
}


