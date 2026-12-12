// SPDX-License-Identifier: AGPL-3.0-only
//! Where the text cursor is: the rectangle where typed text goes, in the
//! window that has the keyboard, as Windows' own magnifier follows it. A
//! receiver that shows a small screen brings the picture near it while the
//! user types. Programs that draw their own text cursor without telling
//! the system have none here.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, GUITHREADINFO};

/// The text cursor, in the desktop's physical pixels when the program is
/// aware of each monitor's scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The text cursor of the window that has the keyboard, if it has one.
pub fn position() -> Option<Caret> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a GUITHREADINFO with its size set, which is all the
    // call writes to; thread 0 is the one in the foreground.
    unsafe { GetGUIThreadInfo(0, &mut info) }.ok()?;
    if info.hwndCaret == HWND::default() {
        return None;
    }
    let r = info.rcCaret;
    let mut corners = [
        POINT {
            x: r.left,
            y: r.top,
        },
        POINT {
            x: r.right,
            y: r.bottom,
        },
    ];
    // SAFETY: `corners` is this program's own array of two points, which the
    // call turns from the caret window's coordinates into the desktop's;
    // the window handle is only a value the system checks.
    unsafe { MapWindowPoints(Some(info.hwndCaret), None, &mut corners) };
    let [a, b] = corners;
    Some(Caret {
        x: a.x,
        y: a.y,
        width: (b.x - a.x).max(1),
        height: (b.y - a.y).max(1),
    })
}
