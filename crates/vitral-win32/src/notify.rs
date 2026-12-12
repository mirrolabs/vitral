// SPDX-License-Identifier: AGPL-3.0-only
//! The small notice Windows shows above an icon beside the clock (a balloon,
//! shown as a notification on Windows 10 and 11): Windows draws it and puts
//! it on the right monitor, as for any program's icon. The icon is the one
//! of the window `window` (the icon library's own); its number there is not
//! told, so the few first numbers are tried until Windows takes one.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_INFO, NIIF_NOSOUND, NIIF_USER, NIM_MODIFY, NOTIFYICONDATAW,
};

/// The most numbers tried for the icon.
const NUMBERS: u32 = 8;

/// `text` into `field`, cut to fit and ended by a zero.
fn put(field: &mut [u16], text: &str) {
    let room = field.len() - 1;
    for (slot, unit) in field.iter_mut().zip(text.encode_utf16().take(room)) {
        *slot = unit;
    }
}

/// Shows a notice with `title` and `text` above the icon of `window`, with
/// the icon's own picture and no sound; true if Windows took it.
pub fn notice(window: isize, title: &str, text: &str) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: HWND(window as *mut c_void),
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_USER | NIIF_NOSOUND,
        ..Default::default()
    };
    put(&mut data.szInfoTitle, title);
    put(&mut data.szInfo, text);
    for number in 1..=NUMBERS {
        data.uID = number;
        // SAFETY: the structure is a complete local, sized in its cbSize,
        // which the call only reads.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            return true;
        }
    }
    false
}
