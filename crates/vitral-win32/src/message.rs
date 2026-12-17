// SPDX-License-Identifier: AGPL-3.0-only
//! A message in a box Windows draws itself (`MessageBoxW`), for what a
//! program has to say when its own window cannot open.

use windows::core::PCWSTR;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};

/// Shows `text` under `title`, with a warning sign and an OK button, and
/// returns once the user closes it.
pub fn warn(title: &str, text: &str) {
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: both strings are zero-terminated UTF-16 that outlive the call,
    // and the box has no owner window.
    let _ = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONWARNING,
        )
    };
}
