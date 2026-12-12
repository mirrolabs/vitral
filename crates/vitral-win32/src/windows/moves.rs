// SPDX-License-Identifier: AGPL-3.0-only
//! A window moved to a monitor, as a device asked: shown again if it was
//! minimised, kept within the monitor's work area and centred there (a
//! maximised window maximised there again), and brought to the front.
//!
//! The window must be among those [`super::list`] gives now and the monitor
//! among those [`super::monitors`] gives now: a handle closed and given to
//! another window meanwhile, or a monitor gone, is refused, not moved.
//!
//! **Without waiting on the window.** The window belongs to another
//! program, which may be busy or hung: it is shown and placed with the
//! calls that post the request to its program (`ShowWindowAsync`,
//! `SetWindowPos` with `SWP_ASYNCWINDOWPOS`) rather than wait for it. Its
//! size is the one it has when neither minimised nor maximised
//! (`GetWindowPlacement`). A window that moved to a monitor of another
//! scale may resize itself for it: a moment later, one that no longer fits
//! the work area is placed again.
//!
//! **The front.** Windows lets a program put a window in the foreground
//! only in some cases (`SetForegroundWindow`), one of them being that the
//! program sent the last input. The sender sends a device's input with
//! `SendInput`, which counts as this program's; a request comes from a
//! device's tap, but its input may not have been the last. So before
//! `SetForegroundWindow` one input is sent that changes nothing: a mouse
//! motion of zero pixels. If Windows still refuses (the user typed on the
//! computer meanwhile, or a program holds the foreground lock), the window
//! is above the other windows of its monitor all the same (`HWND_TOP`), and
//! Windows flashes its taskbar button. `AllowSetForegroundWindow` does not
//! serve: it lets another program take the foreground from one that has
//! it, and this one does not have it.

use std::ffi::c_void;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MonitorFromWindow, MONITOR_DEFAULTTONULL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowPlacement, GetWindowRect, IsIconic, IsZoomed,
    SetForegroundWindow, SetWindowPos, ShowWindowAsync, HWND_TOP, SWP_ASYNCWINDOWPOS,
    SWP_SHOWWINDOW, SW_MAXIMIZE, SW_SHOWNORMAL, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
};

use crate::window_place::{centred, fits, Edges};

/// How long a window is given to take its new place and scale before it
/// is checked or maximised again.
const SETTLE: Duration = Duration::from_millis(100);

/// Why a window was not moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotMoved {
    /// The window is no longer one a user switches between.
    Gone,
    /// No monitor has that name now.
    NoMonitor,
    /// Windows refused to move it, as for a program run as administrator
    /// when this one is not.
    Refused,
}

impl std::fmt::Display for NotMoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NotMoved::Gone => "the window is gone",
            NotMoved::NoMonitor => "no monitor has that name",
            NotMoved::Refused => {
                "Windows refused to move it (a program run as administrator, while \
                 Vitral is not?)"
            }
        })
    }
}

impl std::error::Error for NotMoved {}

/// Moves window `handle` to the monitor of device name `device`, restored,
/// within its work area, centred, and to the front. Returns whether
/// Windows let it take the foreground.
pub fn bring(handle: u64, device: &str) -> Result<bool, NotMoved> {
    if !super::list().iter().any(|w| w.handle == handle) {
        return Err(NotMoved::Gone);
    }
    let monitor = super::monitors().into_iter().find(|m| m.device == device);
    let work = monitor.ok_or(NotMoved::NoMonitor)?.work;
    let window = HWND(handle as usize as *mut c_void);
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: `placement` is a WINDOWPLACEMENT of this frame whose length
    // says so, which the call fills; the handle is of a window the system
    // listed just now.
    unsafe { GetWindowPlacement(window, &mut placement) }.map_err(|_| NotMoved::Gone)?;
    // SAFETY: the handle is of a window the system listed just now, taken
    // by value; the call touches no memory of this program.
    let minimized = unsafe { IsIconic(window) }.as_bool();
    // SAFETY: as above.
    let zoomed = unsafe { IsZoomed(window) }.as_bool();
    let restores_maximized = placement.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0;
    let maximized = zoomed || (minimized && restores_maximized);
    if minimized || zoomed {
        // Its normal size and state, to be placed, maximised again after.
        // SAFETY: as above; the request is posted to the window's program.
        let _ = unsafe { ShowWindowAsync(window, SW_SHOWNORMAL) };
    }
    let normal = placement.rcNormalPosition;
    place(
        window,
        (normal.left, normal.top, normal.right, normal.bottom),
        work,
    )?;
    thread::sleep(SETTLE);
    if maximized {
        // SAFETY: as above.
        let _ = unsafe { ShowWindowAsync(window, SW_MAXIMIZE) };
    } else if let Some(now) = frame(window).filter(|&f| !fits(f, work)) {
        place(window, now, work)?;
    }
    Ok(to_front(window))
}

/// The window's frame, left, top, right and bottom.
fn frame(window: HWND) -> Option<Edges> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a RECT of this frame for the call to write; the
    // handle is of a window the system listed.
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some((rect.left, rect.top, rect.right, rect.bottom))
}

/// Puts the window, of the size `size` has, centred within `work` and no
/// larger, above the other windows, shown; without waiting for its program.
fn place(window: HWND, size: Edges, work: Edges) -> Result<(), NotMoved> {
    let (x, y, width, height) = centred(size, work);
    let flags = SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS;
    // SAFETY: the handle is of a window the system listed; the other values
    // are numbers; the call touches no memory of this program.
    unsafe { SetWindowPos(window, Some(HWND_TOP), x, y, width, height, flags) }
        .map_err(|_| NotMoved::Refused)
}

/// Brings the window to the foreground, after an input of this program
/// that changes nothing (see the module's documentation).
fn to_front(window: HWND) -> bool {
    let still = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: the call reads the one INPUT of this frame, of the size given;
    // a relative motion of zero moves nothing.
    unsafe { SendInput(&[still], size_of::<INPUT>() as i32) };
    // SAFETY: the handle is of a window the system listed, taken by value.
    unsafe { SetForegroundWindow(window) }.as_bool()
}

/// Brings the topmost non-minimized, non-elevated switchable window on the
/// monitor at `(x, y, width, height)` to the foreground if the current
/// foreground window is not already a regular window on that monitor. Returns
/// `true` when focus was actually moved so the caller can briefly settle before
/// sending a keyboard shortcut.
pub fn focus_on_monitor(x: i32, y: i32, width: u32, height: u32) -> bool {
    let center = POINT {
        x: x.saturating_add((width / 2) as i32),
        y: y.saturating_add((height / 2) as i32),
    };
    // SAFETY: `center` is passed by value; the call touches no memory of this program.
    let target = unsafe { MonitorFromPoint(center, MONITOR_DEFAULTTONULL) };
    if target.is_invalid() {
        return false;
    }
    // SAFETY: takes no arguments and touches no memory of this program.
    let fg = unsafe { GetForegroundWindow() };
    if !fg.is_invalid() {
        // SAFETY: `fg` is a handle value checked by the system.
        let fg_mon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) };
        if fg_mon == target && !is_shell_window(fg) {
            return false;
        }
    }
    for win in super::list() {
        if win.minimized || win.elevated {
            continue;
        }
        let hwnd = HWND(win.handle as usize as *mut c_void);
        // SAFETY: `hwnd` is a handle listed just now and checked by the system.
        if unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) } == target {
            return to_front(hwnd);
        }
    }
    false
}

fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
    )
}

fn is_shell_window(window: HWND) -> bool {
    let mut buf = [0u16; 64];
    // SAFETY: `buf` is a local buffer whose length is passed to `GetClassNameW`.
    let len = unsafe { GetClassNameW(window, &mut buf) } as usize;
    if len == 0 || len > buf.len() {
        return false;
    }
    let name = String::from_utf16_lossy(&buf[..len]);
    is_shell_class(&name)
}

#[cfg(test)]
mod tests {
    use super::is_shell_class;

    #[test]
    fn recognizes_taskbar_and_desktop_classes() {
        assert!(is_shell_class("Shell_TrayWnd"));
        assert!(is_shell_class("Shell_SecondaryTrayWnd"));
        assert!(is_shell_class("Progman"));
        assert!(is_shell_class("WorkerW"));
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
    }
}
