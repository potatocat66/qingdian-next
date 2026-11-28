//! 动作与宏的数据模型（与旧版 JSON 字段保持兼容，便于 M4 迁移）。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionKind {
    MouseClick,
    Wait,
    KeyPress,
    MouseScroll,
    FindColor,
    FindImage,
    ExecuteMacro,
    SetVariable,
    If,
    ElseIf,
    Else,
    EndBlock,
    While,
    Loop,
    For,
    Break,
    Continue,
    Log,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotFound {
    Stop,
    SkipStep,
    EndRound,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchScope {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl SearchScope {
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}

/// 一个宏动作；字段沿用旧版命名（PascalCase 之外保留 Expression/VarName/ParamA..C）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Action {
    #[serde(rename = "Type")]
    pub kind: ActionKind,
    pub order: i32,
    pub note: String,

    pub x: i32,
    pub y: i32,
    pub operation: String,
    pub position_mode: String,

    pub wait_seconds: f64,

    pub virtual_key: u32,
    pub modifiers: u32,

    pub direction: String,
    pub notches: i32,

    pub target_color: String,
    pub tolerance: i32,
    pub timeout_ms: i32,

    pub image_path: String,
    pub match_threshold: f64,
    pub offset_x: i32,
    pub offset_y: i32,

    pub target_macro_id: String,
    pub target_macro_name: String,
    pub transfer_mode: String,

    pub expression: String,
    pub var_name: String,
    pub param_a: String,
    pub param_b: String,
    pub param_c: String,

    pub not_found: NotFound,
    pub scope: SearchScope,
}

impl Default for Action {
    fn default() -> Self {
        Self {
            kind: ActionKind::MouseClick,
            order: 0,
            note: String::new(),
            x: 0,
            y: 0,
            operation: "Click".into(),
            position_mode: "Absolute".into(),
            wait_seconds: 0.0,
            virtual_key: 0,
            modifiers: 0,
            direction: "Down".into(),
            notches: 1,
            target_color: "#FFFFFF".into(),
            tolerance: 5,
            timeout_ms: 30000,
            image_path: String::new(),
            match_threshold: 0.8,
            offset_x: 0,
            offset_y: 0,
            target_macro_id: String::new(),
            target_macro_name: String::new(),
            transfer_mode: "Call".into(),
            expression: String::new(),
            var_name: String::new(),
            param_a: String::new(),
            param_b: String::new(),
            param_c: String::new(),
            not_found: NotFound::Stop,
            scope: SearchScope::default(),
        }
    }
}

impl Action {
    pub fn new(kind: ActionKind) -> Self {
        Self { kind, ..Default::default() }
    }

    /// 列表展示用描述（中文，UI 层翻译）。
    pub fn describe(&self) -> String {
        match self.kind {
            ActionKind::Wait => format!("等待 {} 秒", self.wait_seconds),
            ActionKind::MouseClick if self.operation == "MoveTo" => format!("移动到 ({},{})", self.x, self.y),
            ActionKind::MouseClick if self.position_mode == "Current" => format!("点击 当前位置 {}", self.operation),
            ActionKind::MouseClick => format!("点击 ({},{}) {}", self.x, self.y, self.operation),
            ActionKind::KeyPress => format!("按键 0x{:02X}", self.virtual_key),
            ActionKind::MouseScroll => format!("滚轮 {} ×{}", self.direction, self.notches),
            ActionKind::FindColor => format!("找色 {}", self.target_color),
            ActionKind::FindImage => format!("找图 {}", self.image_path),
            ActionKind::ExecuteMacro => format!("执行宏 {}", self.target_macro_name),
            ActionKind::SetVariable => format!("设置 {} = {}", self.var_name, self.expression),
            ActionKind::If => format!("如果 {}", self.expression),
            ActionKind::ElseIf => format!("否则如果 {}", self.expression),
            ActionKind::Else => "否则".into(),
            ActionKind::EndBlock => "结束".into(),
            ActionKind::While => format!("当 {}", self.expression),
            ActionKind::Loop => format!("循环 {} 次", self.expression),
            ActionKind::For => format!("对于 {} = {} 到 {}", self.var_name, self.param_a, self.param_b),
            ActionKind::Break => "跳出循环".into(),
            ActionKind::Continue => "继续下一次".into(),
            ActionKind::Log => format!("日志 {}", self.expression),
        }
    }
}

/// 宏绑定的热键（旧版字段）。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Hotkey {
    pub virtual_key: u32,
    pub modifiers: u32,
}

/// 一个宏（字段与旧版 qingdian v1.3.0 的 Data/*.json 对齐）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
    pub sort_order: i32,
    pub loop_enabled: bool,
    pub loop_count: i32,
    pub loop_interval_ms: i32,
    pub hotkey: Option<Hotkey>,
    pub click_mode: String,
    pub click_interval_ms: i32,
    pub click_double_gap_ms: i32,
    pub click_hold_ms: i32,
    pub click_burst_count: i32,
    pub click_burst_pause_ms: i32,
    pub click_jitter_ms: i32,
    pub click_jitter_px: i32,
    pub actions: Vec<Action>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_click() {
        let a = Action::new(ActionKind::MouseClick);
        assert!(a.describe().contains("点击"));
    }
}


