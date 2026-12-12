// SPDX-License-Identifier: AGPL-3.0-only
//! Limits of typed text ([`crate::Message::Text`]) and diagnostic lines
//! ([`crate::Message::Report`]).

/// The longest text of [`crate::Message::Text`] and
/// [`crate::Message::Report`], in bytes of UTF-8.
pub const MAX_TEXT: usize = 256;

/// Returns true if `text` may travel in [`crate::Message::Text`] or
/// [`crate::Message::Report`]: 1 to [`MAX_TEXT`] bytes without control
/// characters. Keys such as Enter travel as [`crate::Message::Key`].
#[must_use]
pub fn valid_text(text: &str) -> bool {
    (1..=MAX_TEXT).contains(&text.len()) && !text.chars().any(char::is_control)
}
