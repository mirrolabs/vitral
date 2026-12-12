// SPDX-License-Identifier: AGPL-3.0-only
//! Keys as the system takes them. The protocol carries Linux input event
//! codes, which name a key's physical position; Windows takes scan codes of
//! the PC keyboard, which the codes of the main block equal, and X11 takes
//! key codes, the Linux codes plus 8.

use enigo::Key;

/// How to press the key of Linux code `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// A raw code of the system: a scan code on Windows, a key code on X11.
    Raw(u16),
    /// A key the system names, for those whose scan code has a prefix.
    Named(Key),
}

/// The key of Linux code `code`, if the system has it.
pub fn press(code: u32) -> Option<Press> {
    if let Some(key) = extended(code) {
        return Some(Press::Named(key));
    }
    let code = u16::try_from(code).ok()?;
    if cfg!(windows) {
        // The main block, function keys up to F12 and the keypad: scan code
        // set 1 is the Linux code.
        (code <= 88).then_some(Press::Raw(code))
    } else {
        Some(Press::Raw(code + 8))
    }
}

/// True for the Linux codes of the Windows keys, left and right, which
/// open the Start menu.
pub fn opens_start(code: u32) -> bool {
    matches!(code, 125 | 126)
}

/// Keys that Windows sends with a prefixed scan code, by name.
#[cfg(windows)]
fn extended(code: u32) -> Option<Key> {
    Some(match code {
        96 => Key::Return,
        97 => Key::RControl,
        100 => Key::RMenu,
        102 => Key::Home,
        103 => Key::UpArrow,
        104 => Key::PageUp,
        105 => Key::LeftArrow,
        106 => Key::RightArrow,
        107 => Key::End,
        108 => Key::DownArrow,
        109 => Key::PageDown,
        110 => Key::Insert,
        111 => Key::Delete,
        125 => Key::LWin,
        126 => Key::RWin,
        127 => Key::Apps,
        98 => Key::Divide,
        99 => Key::PrintScr,
        _ => return None,
    })
}

/// Elsewhere every key goes by key code.
#[cfg(not(windows))]
fn extended(_code: u32) -> Option<Key> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_block_goes_by_code() {
        // A (30), Escape (1), F12 (88).
        for code in [30, 1, 88] {
            let raw = if cfg!(windows) { code } else { code + 8 };
            assert_eq!(press(u32::from(code)), Some(Press::Raw(raw)));
        }
    }

    #[test]
    fn the_windows_keys_open_start() {
        assert!(opens_start(125) && opens_start(126));
        assert!(!opens_start(56), "Alt does not");
    }

    #[test]
    fn arrows_go_by_name_on_windows() {
        let up = press(103).unwrap();
        if cfg!(windows) {
            assert_eq!(up, Press::Named(Key::UpArrow));
        } else {
            assert_eq!(up, Press::Raw(111));
        }
    }
}
