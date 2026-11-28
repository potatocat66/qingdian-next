//! Linux X11 录制：轮询 QueryPointer / QueryKeymap，喂给跨平台录制状态机。
//!
//! 限制：X11 轮询拿不到滚轮事件（需要 XRecord/XI2），当前不录制滚轮。

#![cfg(target_os = "linux")]

use crate::record::{RecordedEvent, RecorderState, Sample, KEY_SLOTS, slot_vk};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

/// X11 录制器。
pub struct X11Recorder {
    connection: RustConnection,
    root: x11rb::protocol::xproto::Window,
    state: RecorderState,
    keycodes: HashMap<u32, u8>,
}

impl X11Recorder {
    pub fn new() -> Result<Self, String> {
        let (connection, screen_number) =
            RustConnection::connect(None).map_err(|error| format!("连接 X11 失败：{}", error))?;
        let root = connection.setup().roots[screen_number].root;
        let keycodes = load_keycodes(&connection)?;
        Ok(Self {
            connection,
            root,
            state: RecorderState::new(),
            keycodes,
        })
    }

    /// 采样一次并返回新事件。
    pub fn poll(&mut self) -> Result<Vec<RecordedEvent>, String> {
        let pointer = self
            .connection
            .query_pointer(self.root)
            .map_err(|error| error.to_string())?
            .reply()
            .map_err(|error| error.to_string())?;
        let keymap = self
            .connection
            .query_keymap()
            .map_err(|error| error.to_string())?
            .reply()
            .map_err(|error| error.to_string())?;

        let mask = u16::from(pointer.mask);
        let is_pressed = |virtual_key: u32| -> bool {
            let Some(keysym) = crate::linux::vk_to_keysym(virtual_key) else {
                return false;
            };
            let Some(keycode) = self.keycodes.get(&keysym).copied() else {
                return false;
            };
            keymap.keys[keycode as usize / 8] & (1 << (keycode % 8)) != 0
        };

        let mut sample = Sample {
            x: pointer.root_x as i32,
            y: pointer.root_y as i32,
            left: mask & 0x100 != 0,
            right: mask & 0x200 != 0,
            middle: mask & 0x400 != 0,
            ctrl: is_pressed(0x11),
            alt: is_pressed(0x12),
            shift: is_pressed(0x10),
            ..Sample::default()
        };
        for slot in 0..KEY_SLOTS {
            if let Some(virtual_key) = slot_vk(slot) {
                sample.keys[slot] = is_pressed(virtual_key);
            }
        }

        Ok(self.state.feed(sample))
    }

    /// 阻塞录制直到 `stop` 置位；每 `interval_ms` 采样一次。
    pub fn record_until(
        &mut self,
        stop: &AtomicBool,
        interval_ms: u64,
        mut on_event: impl FnMut(RecordedEvent),
    ) {
        let interval = interval_ms.max(5);
        while !stop.load(Ordering::Relaxed) {
            match self.poll() {
                Ok(events) => {
                    for event in events {
                        on_event(event);
                    }
                }
                Err(_) => break,
            }
            thread::sleep(Duration::from_millis(interval));
        }
    }
}

fn load_keycodes(connection: &RustConnection) -> Result<HashMap<u32, u8>, String> {
    let setup = connection.setup();
    let min = setup.min_keycode;
    let count = setup.max_keycode - setup.min_keycode + 1;
    let reply = connection
        .get_keyboard_mapping(min, count)
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| error.to_string())?;

    let per = reply.keysyms_per_keycode.max(1) as usize;
    let mut map = HashMap::new();
    for (index, keysym) in reply.keysyms.iter().enumerate() {
        if *keysym == 0 {
            continue;
        }
        map.entry(*keysym).or_insert(min + (index / per) as u8);
    }
    Ok(map)
}
