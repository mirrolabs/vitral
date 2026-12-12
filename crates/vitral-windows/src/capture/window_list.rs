// SPDX-License-Identifier: AGPL-3.0-only
//! Where the windows are, read with each picture: the receiver copies a
//! window that moved from what it already has instead of receiving its
//! pixels again ([`vitral_sender::screen::moves`]). On Windows they come
//! from `vitral_win32::top_windows`, in stacking order, so that what the
//! windows above one cover is left out of its copy; on X11, where the
//! sender is tested, from `xcap`, in no particular order.

use vitral_sender::screen::{Latest, WindowClass, WindowRect};
use vitral_win32::top_window::TopWindow;

use super::Shown;

/// Tells `latest` where the windows are on the monitor `shown`, just after
/// a picture of it was taken.
#[cfg(windows)]
pub(super) fn tell(latest: &Latest, shown: &Shown) {
    let bounds = (
        shown.x,
        shown.y,
        shown.x.saturating_add(shown.width as i32),
        shown.y.saturating_add(shown.height as i32),
    );
    let all = vitral_win32::top_windows::list_on(bounds);
    latest.set_stacked_windows_with_classes(on_monitor(&all, shown), classes(&all));
}

/// Tells `latest` where the windows are on the monitor `shown`, just after
/// a picture of it was taken.
#[cfg(not(windows))]
pub(super) fn tell(latest: &Latest, shown: &Shown) {
    latest.set_windows(listed(shown));
}

/// The windows `xcap` lists, in the pixels of the monitor `shown`; empty
/// where the system does not say.
#[cfg(not(windows))]
fn listed(shown: &Shown) -> Vec<WindowRect> {
    let Ok(all) = xcap::Window::all() else {
        return Vec::new();
    };
    all.iter()
        .filter(|w| w.is_minimized().is_ok_and(|minimized| !minimized))
        .filter_map(|w| {
            Some(WindowRect {
                id: u64::from(w.id().ok()?),
                x: w.x().ok()? - shown.x,
                y: w.y().ok()? - shown.y,
                width: w.width().ok()?,
                height: w.height().ok()?,
            })
        })
        .collect()
}

/// The classes of the windows of `all`, and which are the shell's own
/// surfaces, the taskbars and the desktop among them, which never play as
/// video ([`TopWindow::shell`]).
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn classes(all: &[TopWindow]) -> Vec<WindowClass> {
    all.iter()
        .map(|w| WindowClass {
            id: w.id,
            class: w.class.clone(),
            shell: w.shell,
        })
        .collect()
}

/// The windows of `all`, topmost first, that show on the monitor `shown`,
/// in its pixels and in the same order: neither minimized nor cloaked,
/// nor overlays that let the pointer through, and with some part on the
/// monitor. A window may reach past the monitor's edges.
// Used on Windows, and by the tests everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn on_monitor(all: &[TopWindow], shown: &Shown) -> Vec<WindowRect> {
    let (right, bottom) = (
        i64::from(shown.x) + i64::from(shown.width),
        i64::from(shown.y) + i64::from(shown.height),
    );
    all.iter()
        .filter(|w| !w.minimized && !w.cloaked && !w.click_through)
        .filter_map(|w| {
            let (l, t, r, b) = w.frame;
            let on = l < r
                && t < b
                && i64::from(r) > i64::from(shown.x)
                && i64::from(b) > i64::from(shown.y)
                && i64::from(l) < right
                && i64::from(t) < bottom;
            on.then_some(())?;
            Some(WindowRect {
                id: w.id,
                x: l.checked_sub(shown.x)?,
                y: t.checked_sub(shown.y)?,
                width: u32::try_from(i64::from(r) - i64::from(l)).ok()?,
                height: u32::try_from(i64::from(b) - i64::from(t)).ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A monitor right of a 1920x1080 one, 2560x1600.
    fn shown() -> Shown {
        Shown {
            name: String::new(),
            model: String::new(),
            x: 1920,
            y: 0,
            width: 2560,
            height: 1600,
            primary: false,
        }
    }

    fn top(id: u64, frame: (i32, i32, i32, i32)) -> TopWindow {
        TopWindow {
            id,
            frame,
            minimized: false,
            cloaked: false,
            click_through: false,
            shell: false,
            class: String::new(),
        }
    }

    #[test]
    fn windows_on_the_monitor_keep_their_order_in_its_pixels() {
        let all = [
            top(3, (1920, 1552, 4480, 1600)),
            top(1, (2020, 100, 3300, 900)),
            top(2, (1900, 50, 2100, 400)),
        ];
        assert_eq!(
            on_monitor(&all, &shown()),
            [
                WindowRect {
                    id: 3,
                    x: 0,
                    y: 1552,
                    width: 2560,
                    height: 48
                },
                WindowRect {
                    id: 1,
                    x: 100,
                    y: 100,
                    width: 1280,
                    height: 800
                },
                // Across the edge with the other monitor: kept, past the
                // monitor's left.
                WindowRect {
                    id: 2,
                    x: -20,
                    y: 50,
                    width: 200,
                    height: 350
                },
            ]
        );
    }

    #[test]
    fn windows_not_shown_on_the_monitor_are_left_out() {
        let hidden = |f: fn(&mut TopWindow)| {
            let mut w = top(9, (2000, 100, 2400, 400));
            f(&mut w);
            w
        };
        let all = [
            hidden(|w| w.minimized = true),
            hidden(|w| w.cloaked = true),
            hidden(|w| w.click_through = true),
            // On the other monitor, and an empty frame.
            top(4, (0, 0, 1920, 1080)),
            top(5, (2000, 100, 2000, 400)),
            // Minimized windows sit far off every monitor.
            top(6, (-32000, -32000, -31840, -31972)),
            top(7, (2000, 100, 2400, 400)),
        ];
        let ids: Vec<u64> = on_monitor(&all, &shown()).iter().map(|w| w.id).collect();
        assert_eq!(ids, [7]);
    }

    #[test]
    fn the_taskbar_and_the_desktop_are_listed_as_the_shells() {
        let mut taskbar = top(3, (1920, 1516, 4480, 1600));
        taskbar.shell = true;
        let mut desktop = top(8, (-8100, 0, 2560, 1600));
        desktop.shell = true;
        let all = [taskbar, top(1, (2020, 100, 3300, 900)), desktop];
        assert_eq!(on_monitor(&all, &shown()).len(), 3, "still listed");
        let shell: Vec<u64> = classes(&all)
            .iter()
            .filter(|c| c.shell)
            .map(|c| c.id)
            .collect();
        assert_eq!(shell, [3, 8]);
    }
}
