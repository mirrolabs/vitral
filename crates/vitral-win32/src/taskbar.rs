// SPDX-License-Identifier: AGPL-3.0-only
//! The taskbar of one monitor, brought to the front: the Start menu opens
//! on the taskbar used last, so the Windows key pressed on a device opens
//! it on that device's monitor rather than on the main one.
//!
//! What the calls take is this program's own: the monitor's place, which
//! the sender knows, and the windows the system lists. Nothing a peer sent
//! reaches them.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowRect, SetForegroundWindow};

/// The window classes of the main taskbar and of the others.
const CLASSES: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];

/// Brings to the front the taskbar whose middle lies on the monitor at
/// `x`, `y`, `width` by `height` desktop pixels. Returns false if that
/// monitor has none (Windows shows taskbars on every monitor only if asked
/// to), or if the system refused.
pub fn bring_forward(x: i32, y: i32, width: u32, height: u32) -> bool {
    let on_monitor = |r: &RECT| {
        let (mx, my) = (
            (i64::from(r.left) + i64::from(r.right)) / 2,
            (i64::from(r.top) + i64::from(r.bottom)) / 2,
        );
        let (x, y) = (i64::from(x), i64::from(y));
        (x..x + i64::from(width)).contains(&mx) && (y..y + i64::from(height)).contains(&my)
    };
    for class in CLASSES {
        let mut after: Option<HWND> = None;
        loop {
            // SAFETY: the class is a static string ending in a zero; the
            // other arguments are none or a window the system gave.
            let found = unsafe { FindWindowExW(None, after, class, PCWSTR::null()) };
            let Ok(found) = found else {
                break;
            };
            if found.is_invalid() {
                break;
            }
            let mut rect = RECT::default();
            // SAFETY: `found` is a window the system listed, and `rect` a
            // place of this function's for the call to write.
            let placed = unsafe { GetWindowRect(found, &mut rect) };
            if placed.is_ok() && on_monitor(&rect) {
                // SAFETY: the call takes a window the system listed by
                // value and touches no memory of this program.
                return unsafe { SetForegroundWindow(found) }.as_bool();
            }
            after = Some(found);
        }
    }
    false
}
