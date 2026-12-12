// SPDX-License-Identifier: AGPL-3.0-only
//! A phone's keyboard, turned into what a computer takes. A phone's
//! keyboard gives text, not keys: it writes into a field, correcting and
//! completing words as it goes, and says little of which keys were pressed.
//! The page keeps a hidden field with a few characters of its own
//! ([`SENTINEL`]) and, at each change, compares it with what it held: the
//! characters that went are erased with Backspace, those that came are
//! typed. Plain Rust, so it is tested without a browser.

use vitral_proto::Message;

/// What the hidden field holds when nothing was typed: two no-break
/// spaces, which keyboards neither correct nor end sentences with, so that
/// Backspace always has something to erase.
pub const SENTINEL: &str = "\u{a0}\u{a0}";
/// Past this many characters the field starts again from [`SENTINEL`].
pub const LONGEST: usize = 40;

/// Linux codes of the keys typing needs.
pub mod keys {
    pub const BACKSPACE: u32 = 14;
    pub const SHIFT: u32 = 42;
}

/// What presses `keys`, Linux codes, one after the other, then lets them go
/// in the reverse order: a single key, or a shortcut as Ctrl, C (copy).
pub fn presses(keys: &[u32]) -> Vec<Message> {
    let press = |key: &u32, pressed| Message::Key { key: *key, pressed };
    let down = keys.iter().map(|k| press(k, true));
    down.chain(keys.iter().rev().map(|k| press(k, false)))
        .collect()
}

/// How many characters were erased from `before` to make `after`, and the
/// characters typed after them.
pub fn change(before: &str, after: &str) -> (usize, String) {
    let kept = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let erased = before.chars().count() - kept;
    (erased, after.chars().skip(kept).collect())
}

/// True if the field should start again from [`SENTINEL`]: the sentinel was
/// erased, or the field grew long.
pub fn starts_again(value: &str) -> bool {
    !value.starts_with(SENTINEL) || value.chars().count() > LONGEST
}

/// The key that types `c` on a US keyboard, and whether Shift is needed;
/// for computers that take keys only, and for shortcuts such as Ctrl+C.
pub fn key_of(c: char) -> Option<(u32, bool)> {
    let code = |name: &str| vitral_proto::keys::evdev(name);
    if c.is_ascii_alphabetic() {
        let name = format!("Key{}", c.to_ascii_uppercase());
        return Some((code(&name)?, c.is_ascii_uppercase()));
    }
    if c.is_ascii_digit() {
        return Some((code(&format!("Digit{c}"))?, false));
    }
    let (name, shift) = match c {
        ' ' => ("Space", false),
        '-' => ("Minus", false),
        '_' => ("Minus", true),
        '=' => ("Equal", false),
        '+' => ("Equal", true),
        '.' => ("Period", false),
        ',' => ("Comma", false),
        '/' => ("Slash", false),
        '?' => ("Slash", true),
        ';' => ("Semicolon", false),
        ':' => ("Semicolon", true),
        '\'' => ("Quote", false),
        '"' => ("Quote", true),
        '!' => ("Digit1", true),
        '@' => ("Digit2", true),
        '#' => ("Digit3", true),
        '$' => ("Digit4", true),
        '%' => ("Digit5", true),
        '&' => ("Digit7", true),
        '*' => ("Digit8", true),
        '(' => ("Digit9", true),
        ')' => ("Digit0", true),
        _ => return None,
    };
    Some((code(name)?, shift))
}

/// Text that may travel as it is: no control characters, and at most
/// [`vitral_proto::MAX_TEXT`] bytes in each piece.
pub fn pieces(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        if piece.len() + c.len_utf8() > vitral_proto::MAX_TEXT {
            pieces.push(std::mem::take(&mut piece));
        }
        piece.push(c);
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> String {
        format!("{SENTINEL}{text}")
    }

    #[test]
    fn typing_and_erasing_are_told_apart() {
        assert_eq!(change(&field(""), &field("h")), (0, "h".into()));
        assert_eq!(change(&field("h"), &field("")), (1, String::new()));
        // A keyboard corrects a word: what changed is erased and retyped.
        assert_eq!(change(&field("teh"), &field("the ")), (2, "he ".into()));
        // Backspace on an empty field erases one of the sentinel's.
        assert_eq!(change(&field(""), "\u{a0}"), (1, String::new()));
        assert_eq!(change(&field("ñ"), &field("ñá")), (0, "á".into()));
    }

    #[test]
    fn the_field_starts_again_when_needed() {
        assert!(!starts_again(&field("hola")));
        assert!(starts_again("\u{a0}"));
        assert!(starts_again(&field(&"x".repeat(LONGEST))));
    }

    #[test]
    fn characters_have_us_keys() {
        assert_eq!(key_of('a'), Some((30, false)));
        assert_eq!(key_of('A'), Some((30, true)));
        assert_eq!(key_of('1'), Some((2, false)));
        assert_eq!(key_of('@'), Some((3, true)));
        assert_eq!(key_of('ñ'), None);
    }

    #[test]
    fn long_text_goes_in_pieces() {
        let long = "ñ".repeat(200);
        let pieces = pieces(&long);
        assert_eq!(pieces.len(), 2);
        assert!(pieces.iter().all(|p| p.len() <= vitral_proto::MAX_TEXT));
        assert_eq!(pieces.concat(), long);
        assert_eq!(super::pieces("a\tb"), ["ab"]);
    }

    fn said(msgs: &[Message]) -> Vec<(u32, bool)> {
        msgs.iter()
            .map(|m| match m {
                Message::Key { key, pressed } => (*key, *pressed),
                other => panic!("not a key: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_key_is_pressed_then_let_go() {
        assert_eq!(said(&presses(&[1])), [(1, true), (1, false)]);
    }

    #[test]
    fn a_shortcut_holds_ctrl_around_its_key() {
        // Ctrl+C, as the corner menu's Copy sends it.
        assert_eq!(
            said(&presses(&[29, 46])),
            [(29, true), (46, true), (46, false), (29, false)]
        );
    }

    #[test]
    fn keys_are_let_go_in_the_reverse_order() {
        assert_eq!(
            said(&presses(&[29, 42, 15])),
            [
                (29, true),
                (42, true),
                (15, true),
                (15, false),
                (42, false),
                (29, false)
            ]
        );
    }

    #[test]
    fn no_keys_press_nothing() {
        assert!(presses(&[]).is_empty());
    }
}
