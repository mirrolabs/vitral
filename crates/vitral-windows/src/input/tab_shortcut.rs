// SPDX-License-Identifier: AGPL-3.0-only
//! Browser tab shortcut recognition and pacing (`Ctrl+Tab`, `Ctrl+Shift+Tab`):
//! ensures the tablet's monitor holds keyboard focus and spaces modifier/Tab
//! transitions slightly so Windows and browsers never drop `Ctrl` on rapid
//! sub-millisecond synthetic key bursts.

use std::collections::VecDeque;
use std::thread;
use std::time::Duration;

use enigo::{Direction, Enigo, Keyboard};
use vitral_proto::Message;

use super::Area;
use crate::keys::{self, Press};

/// Linux key codes for the browser tab shortcuts (`Ctrl+Tab`, `Ctrl+Shift+Tab`).
pub(super) const CTRL_LEFT: u32 = 29;
const SHIFT_LEFT: u32 = 42;
const TAB_KEY: u32 = 15;

/// Pause after bringing this monitor's top window forward before sending a tab shortcut.
const FOCUS_SETTLE: Duration = Duration::from_millis(15);
/// Pause between modifier and Tab steps so Windows/browsers never miss `Ctrl` on
/// sub-millisecond synthetic key bursts during heavy tab switches.
const SHORTCUT_STEP: Duration = Duration::from_millis(8);

/// Recognizes a complete `Ctrl+Tab` or `Ctrl+Shift+Tab` shortcut burst arriving
/// right behind `Key { key: CTRL_LEFT, pressed: true }`, draining its remaining
/// messages from `pending`. Leaves ordinary held-modifier input untouched.
pub(super) fn take(pending: &mut VecDeque<Message>) -> Option<&'static [u32]> {
    const NEXT: [Message; 3] = [
        Message::Key {
            key: TAB_KEY,
            pressed: true,
        },
        Message::Key {
            key: TAB_KEY,
            pressed: false,
        },
        Message::Key {
            key: CTRL_LEFT,
            pressed: false,
        },
    ];
    const PREV: [Message; 5] = [
        Message::Key {
            key: SHIFT_LEFT,
            pressed: true,
        },
        Message::Key {
            key: TAB_KEY,
            pressed: true,
        },
        Message::Key {
            key: TAB_KEY,
            pressed: false,
        },
        Message::Key {
            key: SHIFT_LEFT,
            pressed: false,
        },
        Message::Key {
            key: CTRL_LEFT,
            pressed: false,
        },
    ];
    if pending.len() >= NEXT.len() && pending.iter().take(NEXT.len()).eq(NEXT.iter()) {
        pending.drain(..NEXT.len());
        return Some(&[CTRL_LEFT, TAB_KEY]);
    }
    if pending.len() >= PREV.len() && pending.iter().take(PREV.len()).eq(PREV.iter()) {
        pending.drain(..PREV.len());
        return Some(&[CTRL_LEFT, SHIFT_LEFT, TAB_KEY]);
    }
    None
}

pub(super) fn play(enigo: &mut Enigo, area: Area, combo: &[u32]) {
    if focus_on(area) {
        thread::sleep(FOCUS_SETTLE);
    }
    let Some((&last, modifiers)) = combo.split_last() else {
        return;
    };
    for &key in modifiers {
        send_key(enigo, key, true);
    }
    thread::sleep(SHORTCUT_STEP);
    send_key(enigo, last, true);
    thread::sleep(SHORTCUT_STEP);
    send_key(enigo, last, false);
    thread::sleep(SHORTCUT_STEP);
    for &key in modifiers.iter().rev() {
        send_key(enigo, key, false);
    }
}

fn send_key(enigo: &mut Enigo, key: u32, pressed: bool) {
    let direction = if pressed {
        Direction::Press
    } else {
        Direction::Release
    };
    let res = match keys::press(key) {
        Some(Press::Raw(code)) => enigo.raw(code, direction),
        Some(Press::Named(named)) => enigo.key(named, direction),
        None => Ok(()),
    };
    if let Err(e) = res {
        say!("input: {e}");
    }
}

#[cfg(windows)]
fn focus_on(area: Area) -> bool {
    vitral_win32::windows::moves::focus_on_monitor(area.x, area.y, area.width, area.height)
}

#[cfg(not(windows))]
fn focus_on(_: Area) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: u32, pressed: bool) -> Message {
        Message::Key { key, pressed }
    }

    #[test]
    fn recognizes_next_and_prev_tab_bursts_and_leaves_trailing_messages() {
        let mut pending = VecDeque::from([
            key(TAB_KEY, true),
            key(TAB_KEY, false),
            key(CTRL_LEFT, false),
            key(30, true),
        ]);
        assert_eq!(take(&mut pending), Some(&[CTRL_LEFT, TAB_KEY][..]));
        assert_eq!(pending, VecDeque::from([key(30, true)]));

        let mut prev = VecDeque::from([
            key(SHIFT_LEFT, true),
            key(TAB_KEY, true),
            key(TAB_KEY, false),
            key(SHIFT_LEFT, false),
            key(CTRL_LEFT, false),
        ]);
        assert_eq!(take(&mut prev), Some(&[CTRL_LEFT, SHIFT_LEFT, TAB_KEY][..]));
        assert!(prev.is_empty());
    }

    #[test]
    fn leaves_ordinary_ctrl_input_untouched() {
        let mut ctrl_c = VecDeque::from([key(46, true), key(46, false), key(CTRL_LEFT, false)]);
        assert_eq!(take(&mut ctrl_c), None);
        assert_eq!(ctrl_c.len(), 3);

        let mut held = VecDeque::new();
        assert_eq!(take(&mut held), None);
    }
}
