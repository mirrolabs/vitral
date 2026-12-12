// SPDX-License-Identifier: AGPL-3.0-only
//! A browser window minimized and restored on a steady screen whose
//! windows decide where the video shows: whether its animation, which the
//! desktop's composition draws while the window list already says where it
//! ends, goes as video, the taskbar staying exact, with nothing of the
//! browser left behind.
//!
//! A window minimized leaves the list at once, and shrinks towards its
//! taskbar button over some 250 ms; restored, it is listed at once in its
//! place and grows from the button.

use super::listed::{shown, Area, Window};
use super::{serve_listed, Listed, Report, Run};
use crate::screen::WindowRect;

/// The screen: 32 by 20 tiles.
const SIZE: (u32, u32) = (1024, 640);
/// The taskbar, the browser above the rest of the screen, and the
/// browser's taskbar button, as left, top, right and bottom.
const TASKBAR: Area = (0, 608, 1024, 640);
const BROWSER: Area = (0, 0, 1024, 608);
const BUTTON: Area = (64, 608, 128, 640);
/// When the animation starts, how long it lasts, and the frames after: a
/// second, far longer than a still area takes to go back to exact
/// (`tiles::SETTLE_QUICK`).
const STARTS: u32 = 90;
const STEPS: u32 = 15;
const FRAMES: u32 = STARTS + STEPS + 60;

fn inside((x0, y0, x1, y1): Area, x: u32, y: u32) -> bool {
    x >= x0 && x < x1 && y >= y0 && y < y1
}

/// How far the browser is shown at frame `i`, out of [`STEPS`]: all of it
/// before a minimize, none of it after.
fn shown_steps(i: u32, restores: bool) -> u32 {
    let step = i.saturating_sub(STARTS).min(STEPS);
    if restores {
        step
    } else {
        STEPS - step
    }
}

/// The desktop's icons, the taskbar on top, and the browser's page shrunk
/// from its place towards its button as far as it is not shown.
fn picture(restores: bool, i: u32, out: &mut [u32]) {
    let k = shown_steps(i, restores);
    let lerp = |a: u32, b: u32| (a * (STEPS - k) + b * k) / STEPS;
    let page = (
        lerp(BUTTON.0, BROWSER.0),
        lerp(BUTTON.1, BROWSER.1),
        lerp(BUTTON.2, BROWSER.2),
        lerp(BUTTON.3, BROWSER.3),
    );
    let (pw, ph) = ((page.2 - page.0).max(1), (page.3 - page.1).max(1));
    for (p, px) in out.iter_mut().enumerate() {
        let (x, y) = (p as u32 % SIZE.0, p as u32 / SIZE.0);
        *px = if inside(TASKBAR, x, y) {
            0x0020_2020 + (x / 48 % 2) * 0x0010_1010
        } else if k > 0 && inside(page, x, y) {
            // The page scaled into what is shown of it.
            let (u, v) = ((x - page.0) * 1024 / pw, (y - page.1) * 608 / ph);
            if (u / 12 + v / 20) % 7 == 0 {
                0x0030_3030
            } else if v < 80 {
                0x0035_6ad0
            } else {
                0x00f0_f0f0
            }
        } else if (x / 48 + y / 48) % 2 == 0 {
            0x0025_d366
        } else {
            0x00e0_2020
        };
    }
}

fn rect(id: u64, (x0, y0, x1, y1): Area) -> WindowRect {
    WindowRect {
        id,
        x: x0 as i32,
        y: y0 as i32,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// The windows listed at frame `i`: the taskbar, the browser while it is
/// not minimized, and the desktop.
fn windows(i: u32, restores: bool) -> Vec<Window> {
    let listed = if restores { i >= STARTS } else { i < STARTS };
    let mut list: Vec<Window> = vec![(rect(1, TASKBAR), "Shell_TrayWnd", true)];
    if listed {
        list.push((rect(0xb0, BROWSER), "Chrome_WidgetWin_1", false));
    }
    list.push((rect(3, (0, 0, SIZE.0, SIZE.1)), "Progman", true));
    list
}

/// Serves the browser minimized, or restored if `restores`.
fn run(restores: bool) -> Report {
    let picture = move |i: u32, out: &mut [u32]| picture(restores, i, out);
    let run = Run {
        size: SIZE,
        frames: FRAMES,
        picture: &picture,
        finger: &|_| None,
    };
    let listed = Listed {
        windows: &|i| windows(i, restores),
        input: &|_| None,
    };
    serve_listed(&run, &listed)
}

#[test]
fn a_window_minimized_or_restored_animates_as_video_and_leaves_nothing_behind() {
    let span = (STARTS + 1, STARTS + STEPS + 1);
    for (name, restores) in [("minimized", false), ("restored", true)] {
        let report = run(restores);
        let (frames, video, beside) = shown(&report, SIZE.0, BROWSER, span, &[BROWSER]);
        eprintln!(
            "{name}: {frames} frames, {video} as video; {beside} looks with the taskbar \
             in the video; left behind {}",
            report.stale_at_end
        );
        assert!(frames >= STEPS - 1, "{name}: {frames}");
        // A restore's first steps, a few tiles over the taskbar button,
        // are small changes, which go exactly.
        let small = if restores { 3 } else { 1 };
        assert!(
            video + small >= frames,
            "{name}: {video} of {frames} as video"
        );
        assert_eq!(beside, 0, "{name}: the taskbar showed the video");
        assert_eq!((report.shown_at_end, report.stale_at_end), (0, 0), "{name}");
    }
}
