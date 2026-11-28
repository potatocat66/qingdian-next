//! 脚本基础类型：值、变量表、块结构校验、数值格式化。

use std::collections::HashMap;

/// 脚本值：数字 / 文本 / 布尔。
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
}

impl Value {
    pub fn truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Number(n) => n.abs() > f64::EPSILON,
            Value::Text(s) => !s.is_empty(),
        }
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, Value::Number(_) | Value::Bool(_))
    }

    pub fn as_number(&self) -> f64 {
        match self {
            Value::Number(n) => *n,
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::Text(s) => s.parse().unwrap_or(0.0),
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Value::Number(n) => format_number(*n),
            Value::Bool(b) => b.to_string(),
            Value::Text(s) => s.clone(),
        }
    }

    /// 数值优先比较；任一侧为文本时按字典序。
    pub fn compare(&self, other: &Value) -> std::cmp::Ordering {
        if self.is_numeric() && other.is_numeric() {
            self.as_number()
                .partial_cmp(&other.as_number())
                .unwrap_or(std::cmp::Ordering::Equal)
        } else {
            self.as_text().cmp(&other.as_text())
        }
    }

    pub fn equals(&self, other: &Value) -> bool {
        if self.is_numeric() && other.is_numeric() {
            (self.as_number() - other.as_number()).abs() < 1e-9
        } else {
            self.as_text() == other.as_text()
        }
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_text())
    }
}

/// 与旧版 C# 一致的数值格式：整数不带小数，浮点最多 6 位。
pub fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    if (value - value.round()).abs() < 1e-9 && value.abs() < 1e15 {
        return format!("{}", value.round() as i64);
    }
    let mut text = format!("{:.6}", value);
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

/// 脚本运行期变量表（名字大小写不敏感）。
#[derive(Debug, Default)]
pub struct Variables {
    values: HashMap<String, Value>,
}

impl Variables {
    pub fn set(&mut self, name: &str, value: Value) {
        self.values.insert(name.to_ascii_lowercase(), value);
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(&name.to_ascii_lowercase())
    }

    pub fn clear(&mut self) {
        self.values.clear();
    }
}

/// 结构校验：块必须成对、分支必须属于 if、break/continue 必须在循环内。
pub fn validate(actions: &[crate::model::Action]) -> Result<(), String> {
    use crate::model::ActionKind;
    use crate::model::ActionKind::*;

    let mut stack: Vec<ActionKind> = Vec::new();
    for (i, action) in actions.iter().enumerate() {
        match action.kind {
            If | While | Loop | For => stack.push(action.kind),
            ElseIf | Else => {
                if !matches!(stack.last(), Some(If)) {
                    return Err(format!("第 {} 个动作：分支没有对应的 if", i + 1));
                }
            }
            EndBlock => {
                if stack.pop().is_none() {
                    return Err(format!("第 {} 个动作：多余的 end", i + 1));
                }
            }
            Break | Continue => {
                let in_loop = stack.iter().any(|k| matches!(k, While | Loop | For));
                if !in_loop {
                    return Err(format!("第 {} 个动作：break/continue 只能在循环里", i + 1));
                }
            }
            _ => {}
        }
    }
    if let Some(open) = stack.last() {
        return Err(format!("有未闭合的块：{:?}", open));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, ActionKind};

    #[test]
    fn number_format() {
        assert_eq!(format_number(15.0), "15");
        assert_eq!(format_number(0.5), "0.5");
        assert_eq!(format_number(1.0 / 3.0), "0.333333");
    }

    #[test]
    fn compare_numeric_then_text() {
        assert_eq!(
            Value::Number(2.0).compare(&Value::Number(10.0)),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            Value::Text("b".into()).compare(&Value::Text("a".into())),
            std::cmp::Ordering::Greater
        );
    }

    #[test]
    fn validate_balanced() {
        let actions = vec![Action::new(ActionKind::If), Action::new(ActionKind::EndBlock)];
        assert!(validate(&actions).is_ok());
    }

    #[test]
    fn validate_unbalanced() {
        assert!(validate(&[Action::new(ActionKind::While)]).is_err());
    }
}
