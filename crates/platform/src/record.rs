//! 录制状态机（平台无关）：把输入快照序列变成录制事件。
//!
//! 各平台只需要定期采集 `Sample`（光标位置、按键状态、按下键集合），
//! 由 `RecorderState` 做去重与组合键判定，保证录制逻辑只有一份实现。

use qingdian_core::model::{Action, ActionKind, MouseButton};

/// 录制事件。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RecordedEvent {
    Click { x: i32, y: i32, button: MouseButton },
    Scroll { x: i32, y: i32, up: bool },
    Key { virtual_key: u32, modifiers: u32 },
    Move { x: i32, y: i32 },
}

/// 一次输入快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub x: i32,
    pub y: i32,
    pub left: bool,
    pub right: bool,
    pub middle: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// 按版本位图：索引由 `vk_slot` 计算。
    pub keys: [bool; KEY_SLOTS],
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            left: false,
            right: false,
            middle: false,
            ctrl: false,
            alt: false,
            shift: false,
            keys: [false; KEY_SLOTS],
        }
    }
}

impl Sample {
    pub fn key(&self, virtual_key: u32) -> bool {
        vk_slot(virtual_key)
            .map(|slot| self.keys[slot])
            .unwrap_or(false)
    }

    pub fn set_key(&mut self, virtual_key: u32, pressed: bool) {
        if let Some(slot) = vk_slot(virtual_key) {
            self.keys[slot] = pressed;
        }
    }

    fn modifiers(&self) -> u32 {
        let mut modifiers = 0;
        if self.alt {
            modifiers |= 1;
        }
        if self.ctrl {
            modifiers |= 2;
        }
        if self.shift {
            modifiers |= 4;
        }
        modifiers
    }
}

/// 需要跟踪的按键总数。
pub const KEY_SLOTS: usize = 26 + 10 + 24 + 16;

/// VK → 槽位（只覆盖我们关心的常用键）。
pub fn vk_slot(virtual_key: u32) -> Option<usize> {
    match virtual_key {
        0x41..=0x5A => Some((virtual_key - 0x41) as usize),
        0x30..=0x39 => Some(26 + (virtual_key - 0x30) as usize),
        0x70..=0x87 => Some(36 + (virtual_key - 0x70) as usize),
        0x20 => Some(60),
        0x0D => Some(61),
        0x09 => Some(62),
        0x1B => Some(63),
        0x08 => Some(64),
        0x2E => Some(65),
        0x2D => Some(66),
        0x24 => Some(67),
        0x23 => Some(68),
        0x21 => Some(69),
        0x22 => Some(70),
        0x25 => Some(71),
        0x26 => Some(72),
        0x27 => Some(73),
        0x28 => Some(74),
        0x5B => Some(75),
        _ => None,
    }
}

/// 槽位 → VK（测试与遍历用）。
pub fn slot_vk(slot: usize) -> Option<u32> {
    match slot {
        0..=25 => Some(0x41 + slot as u32),
        26..=35 => Some(0x30 + (slot - 26) as u32),
        36..=59 => Some(0x70 + (slot - 36) as u32),
        60 => Some(0x20),
        61 => Some(0x0D),
        62 => Some(0x09),
        63 => Some(0x1B),
        64 => Some(0x08),
        65 => Some(0x2E),
        66 => Some(0x2D),
        67 => Some(0x24),
        68 => Some(0x23),
        69 => Some(0x21),
        70 => Some(0x22),
        71 => Some(0x25),
        72 => Some(0x26),
        73 => Some(0x27),
        74 => Some(0x28),
        75 => Some(0x5B),
        _ => None,
    }
}

/// 录制状态机。
#[derive(Debug, Default)]
pub struct RecorderState {
    previous: Option<Sample>,
}

impl RecorderState {
    pub fn new() -> Self {
        Self::default()
    }

    /// 输入新快照，返回本次产生的事件。
    pub fn feed(&mut self, sample: Sample) -> Vec<RecordedEvent> {
        let mut events = Vec::new();
        let Some(previous) = self.previous else {
            self.previous = Some(sample);
            return events;
        };

        // 鼠标按键：按下时记录一次点击
        for (was, is, button) in [
            (previous.left, sample.left, MouseButton::Left),
            (previous.right, sample.right, MouseButton::Right),
            (previous.middle, sample.middle, MouseButton::Middle),
        ] {
            if !was && is {
                events.push(RecordedEvent::Click {
                    x: sample.x,
                    y: sample.y,
                    button,
                });
            }
        }

        // 键盘：新按下的非修饰键 → 带当前修饰键的按键事件
        let modifiers = sample.modifiers();
        for slot in 0..KEY_SLOTS {
            if !previous.keys[slot] && sample.keys[slot] {
                if let Some(virtual_key) = slot_vk(slot) {
                    events.push(RecordedEvent::Key {
                        virtual_key,
                        modifiers,
                    });
                }
            }
        }

        // 移动轨迹（变化超过 2px 才算，减少噪声）
        if previous.x != sample.x || previous.y != sample.y {
            let distance = (sample.x - previous.x).abs() + (sample.y - previous.y).abs();
            if distance >= 2 {
                events.push(RecordedEvent::Move {
                    x: sample.x,
                    y: sample.y,
                });
            }
        }

        self.previous = Some(sample);
        events
    }

    /// 重置（开始录制时调用）。
    pub fn reset(&mut self) {
        self.previous = None;
    }
}

/// 把录制事件转换成动作（坐标绝对定位；移动轨迹默认丢弃）。
pub fn to_actions(events: &[RecordedEvent]) -> Vec<Action> {
    to_actions_with_moves(events, false)
}

/// 转换录制事件；`include_moves` 为真时把移动轨迹转成 MoveTo 动作。
pub fn to_actions_with_moves(events: &[RecordedEvent], include_moves: bool) -> Vec<Action> {
    let mut actions = Vec::new();
    for event in events {
        match *event {
            RecordedEvent::Click { x, y, button } => {
                let mut action = Action::new(ActionKind::MouseClick);
                action.operation = match button {
                    MouseButton::Left => "Click",
                    MouseButton::Right => "RightClick",
                    MouseButton::Middle => "MiddleClick",
                }
                .to_string();
                action.position_mode = "Absolute".to_string();
                action.x = x;
                action.y = y;
                action.param_a = x.to_string();
                action.param_b = y.to_string();
                actions.push(action);
            }
            RecordedEvent::Scroll { up, .. } => {
                let mut action = Action::new(ActionKind::MouseScroll);
                action.direction = if up { "Up" } else { "Down" }.to_string();
                action.notches = 1;
                actions.push(action);
            }
            RecordedEvent::Key {
                virtual_key,
                modifiers,
            } => {
                let mut action = Action::new(ActionKind::KeyPress);
                action.virtual_key = virtual_key;
                action.modifiers = modifiers;
                actions.push(action);
            }
            RecordedEvent::Move { x, y } => {
                if include_moves {
                    let mut action = Action::new(ActionKind::MouseClick);
                    action.operation = "MoveTo".to_string();
                    action.position_mode = "Absolute".to_string();
                    action.x = x;
                    action.y = y;
                    action.param_a = x.to_string();
                    action.param_b = y.to_string();
                    actions.push(action);
                }
            }
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_click_once_per_press() {
        let mut state = RecorderState::new();
        let mut sample = Sample::default();
        assert!(state.feed(sample).is_empty());

        sample.left = true;
        let events = state.feed(sample);
        assert_eq!(
            events,
            vec![RecordedEvent::Click {
                x: 0,
                y: 0,
                button: MouseButton::Left
            }]
        );

        // 按住不放不再重复记录
        assert!(state.feed(sample).is_empty());

        sample.left = false;
        assert!(state.feed(sample).is_empty());
    }

    #[test]
    fn records_combo_keys_with_modifiers() {
        let mut state = RecorderState::new();
        let mut sample = Sample::default();
        state.feed(sample);

        sample.ctrl = true;
        state.feed(sample);
        sample.set_key(0x53, true); // S
        let events = state.feed(sample);
        assert_eq!(
            events,
            vec![RecordedEvent::Key {
                virtual_key: 0x53,
                modifiers: 2
            }]
        );
    }

    #[test]
    fn records_moves_when_distance_enough() {
        let mut state = RecorderState::new();
        let mut sample = Sample::default();
        state.feed(sample);
        sample.x = 1;
        assert!(state.feed(sample).is_empty()); // 距离不足 2px
        sample.x = 5;
        assert_eq!(
            state.feed(sample),
            vec![RecordedEvent::Move { x: 5, y: 0 }]
        );
    }

    #[test]
    fn converts_to_actions() {
        let events = vec![
            RecordedEvent::Click {
                x: 10,
                y: 20,
                button: MouseButton::Right,
            },
            RecordedEvent::Key {
                virtual_key: 0x41,
                modifiers: 4,
            },
            RecordedEvent::Move { x: 1, y: 1 },
        ];
        let actions = to_actions(&events);
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].operation, "RightClick");
        assert_eq!(actions[0].x, 10);
        assert_eq!(actions[1].virtual_key, 0x41);
        assert_eq!(actions[1].modifiers, 4);
    }

    #[test]
    fn slot_roundtrip() {
        for slot in 0..KEY_SLOTS {
            let vk = slot_vk(slot).expect("槽位有效");
            assert_eq!(vk_slot(vk), Some(slot));
        }
    }
}

