//! 脚本引擎 v2 的 Rust 移植（占位：先落地值类型与接口，M1 完成解析与执行）。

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

    pub fn as_number(&self) -> f64 {
        match self {
            Value::Number(n) => *n,
            Value::Bool(b) => if *b { 1.0 } else { 0.0 },
            Value::Text(s) => s.parse().unwrap_or(0.0),
        }
    }
}

/// 脚本运行期变量表（内置变量由宿主注入）。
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
}

/// 结构校验：if/while/loop/for 必须成对 end。
pub fn validate(actions: &[crate::model::Action]) -> Result<(), String> {
    use crate::model::ActionKind;
    use crate::model::ActionKind::*;
    let mut stack: Vec<ActionKind> = Vec::new();
    for (i, action) in actions.iter().enumerate() {
        match action.kind {
            If | While | Loop | For => stack.push(action.kind),
            ElseIf | Else => {
                if !matches!(stack.last(), Some(If)) {
                    return Err(format!("第 {} 个动作：{} 没有对应的 if", i + 1, action.kind as u8));
                }
            }
            EndBlock => {
                if stack.pop().is_none() {
                    return Err(format!("第 {} 个动作：多余的 end", i + 1));
                }
            }
            Break | Continue => {
                if !stack.iter().any(|k| matches!(k, While | Loop | For)) {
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
    fn validate_balanced() {
        let actions = vec![
            Action::new(ActionKind::If),
            Action::new(ActionKind::EndBlock),
        ];
        assert!(validate(&actions).is_ok());
    }

    #[test]
    fn validate_unbalanced() {
        let actions = vec![Action::new(ActionKind::While)];
        assert!(validate(&actions).is_err());
    }
}
