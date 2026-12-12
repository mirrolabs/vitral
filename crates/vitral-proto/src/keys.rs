// SPDX-License-Identifier: AGPL-3.0-only
//! Keys as the protocol carries them: Linux input event codes, which name
//! the physical position of a key, not the character it produces.
//!
//! Receivers map a key's name in the W3C UI Events `KeyboardEvent.code`
//! list, which browsers report and window toolkits follow, to its code.

/// The Linux input event code of the key whose `KeyboardEvent.code` is
/// `code`, or `None` for a name this table does not know.
#[must_use]
pub fn evdev(code: &str) -> Option<u32> {
    if let Some(letter) = code.strip_prefix("Key") {
        const ORDER: &str = "QWERTYUIOPASDFGHJKLZXCVBNM";
        const CODES: [u32; 26] = [
            16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 30, 31, 32, 33, 34, 35, 36, 37, 38, 44, 45, 46,
            47, 48, 49, 50,
        ];
        if letter.len() == 1 {
            return ORDER.find(letter).map(|i| CODES[i]);
        }
        return None;
    }
    if let Some(d) = code.strip_prefix("Digit") {
        return match d.parse::<u32>().ok()? {
            0 => Some(11),
            n @ 1..=9 => Some(n + 1),
            _ => None,
        };
    }
    if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return match n {
            1..=10 => Some(58 + n),
            11 => Some(87),
            12 => Some(88),
            13..=24 => Some(170 + n),
            _ => None,
        };
    }
    Some(match code {
        "Escape" => 1,
        "Minus" => 12,
        "Equal" => 13,
        "Backspace" => 14,
        "Tab" => 15,
        "BracketLeft" => 26,
        "BracketRight" => 27,
        "Enter" => 28,
        "ControlLeft" => 29,
        "Semicolon" => 39,
        "Quote" => 40,
        "Backquote" => 41,
        "ShiftLeft" => 42,
        "Backslash" => 43,
        "Comma" => 51,
        "Period" => 52,
        "Slash" => 53,
        "ShiftRight" => 54,
        "NumpadMultiply" => 55,
        "AltLeft" => 56,
        "Space" => 57,
        "CapsLock" => 58,
        "NumLock" => 69,
        "ScrollLock" => 70,
        "Numpad7" => 71,
        "Numpad8" => 72,
        "Numpad9" => 73,
        "NumpadSubtract" => 74,
        "Numpad4" => 75,
        "Numpad5" => 76,
        "Numpad6" => 77,
        "NumpadAdd" => 78,
        "Numpad1" => 79,
        "Numpad2" => 80,
        "Numpad3" => 81,
        "Numpad0" => 82,
        "NumpadDecimal" => 83,
        // The extra key of ISO keyboards, next to the left Shift: `<` and `>`
        // on Spanish and Latin American layouts.
        "IntlBackslash" => 86,
        "IntlRo" => 89,
        "NumpadEnter" => 96,
        "ControlRight" => 97,
        "NumpadDivide" => 98,
        "PrintScreen" => 99,
        "AltRight" => 100,
        "Home" => 102,
        "ArrowUp" => 103,
        "PageUp" => 104,
        "ArrowLeft" => 105,
        "ArrowRight" => 106,
        "End" => 107,
        "ArrowDown" => 108,
        "PageDown" => 109,
        "Insert" => 110,
        "Delete" => 111,
        "AudioVolumeMute" => 113,
        "AudioVolumeDown" => 114,
        "AudioVolumeUp" => 115,
        "NumpadEqual" => 117,
        "Pause" => 119,
        "NumpadComma" => 121,
        "IntlYen" => 124,
        "MetaLeft" => 125,
        "MetaRight" => 126,
        "ContextMenu" => 127,
        _ => return None,
    })
}
