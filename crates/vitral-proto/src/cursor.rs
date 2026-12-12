// SPDX-License-Identifier: AGPL-3.0-only
//! Limits of the cursor messages ([`crate::Message::CursorShape`],
//! [`crate::Message::CursorDensity`]).

/// The longest cursor name of [`crate::Message::CursorShape`], in bytes.
pub const MAX_CURSOR_NAME: usize = 32;
/// The highest [`crate::Message::CursorDensity`]: picture pixels per output
/// pixel along each side.
pub const MAX_CURSOR_DENSITY: u8 = 4;

/// Returns true if `name` is a valid [`crate::Message::CursorShape`] name:
/// 1 to [`MAX_CURSOR_NAME`] bytes of lowercase ASCII letters, digits and
/// hyphens.
#[must_use]
pub fn valid_cursor_name(name: &str) -> bool {
    (1..=MAX_CURSOR_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
