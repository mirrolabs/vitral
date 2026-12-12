// SPDX-License-Identifier: AGPL-3.0-only
//! A window minimized over a full-screen browser where a caret blinks, on a
//! steady screen whose windows decide where the video shows: whether all of
//! its last place, its edge ring included, goes back to exact at once, a
//! few frames after the animation ends, with no old picture shown
//! meanwhile.
//!
//! The window's right and bottom edges cover less than half of their
//! tiles: an edge ring, which no window owns while the window is listed and
//! the browser owns once it left. The browser's caret blinks where the
//! window was, a small change of a window that does not play.

use super::listed::{Area, Window};
use super::{serve_listed, Listed, Report, Run};
use crate::motion::TILE;
use crate::screen::WindowRect;

/// The screen: 32 by 20 tiles.
const SIZE: (u32, u32) = (1024, 640);
/// The taskbar, the browser below the window, the window, and the window's
/// taskbar button, as left, top, right and bottom.
const TASKBAR: Area = (0, 608, 1024, 640);
const BROWSER: Area = (0, 0, 1024, 608);
const WINDOW: Area = (160, 96, 680, 490);
const BUTTON: Area = (640, 608, 704, 640);
/// The browser's caret, under the window while it shows.
const CARET: Area = (300, 300, 302, 320);
/// When the animation starts and how long it lasts, in frames, how often
/// the caret turns, and the frames after the animation.
const STARTS: u32 = 90;
const STEPS: u32 = 12;
const BLINK: u32 = 30;
const FRAMES: u32 = STARTS + STEPS + 150;
/// The frames after the animation's last picture by which no tile shows
/// the video: the time a tile must stand still (`tiles::SETTLE_QUICK`, four
/// frames), the frame that carries its exact pixels, and one to spare.
const EMPTY_WITHIN: u32 = 8;

fn inside((x0, y0, x1, y1): Area, x: u32, y: u32) -> bool {
    x >= x0 && x < x1 && y >= y0 && y < y1
}

/// The taskbar, the browser's page with its caret, and the window shrunk
/// from its place towards its button, with a dark border.
fn picture(i: u32, out: &mut [u32]) {
    let k = STEPS - i.saturating_sub(STARTS).min(STEPS);
    let lerp = |a: u32, b: u32| (a * (STEPS - k) + b * k) / STEPS;
    let w = (
        lerp(BUTTON.0, WINDOW.0),
        lerp(BUTTON.1, WINDOW.1),
        lerp(BUTTON.2, WINDOW.2),
        lerp(BUTTON.3, WINDOW.3),
    );
    let caret = i / BLINK % 2 == 0;
    for (p, px) in out.iter_mut().enumerate() {
        let (x, y) = (p as u32 % SIZE.0, p as u32 / SIZE.0);
        *px = if inside(TASKBAR, x, y) {
            0x0020_2020 + (x / 48 % 2) * 0x0010_1010
        } else if k > 0 && inside(w, x, y) {
            let edge = x < w.0 + 2 || x + 2 >= w.2 || y < w.1 + 2 || y + 2 >= w.3;
            if edge {
                0x0010_1010
            } else if ((x - w.0) / 12 + (y - w.1) / 20) % 5 == 0 {
                0x00d0_6a35
            } else {
                0x00f8_f8f0
            }
        } else if caret && inside(CARET, x, y) {
            0x0000_0000
        } else if (x / 12 + y / 20) % 7 == 0 {
            0x0030_3030
        } else {
            0x00f0_f0f0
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

/// The windows listed at frame `i`: the taskbar, the window until it is
/// minimized, the browser and the desktop.
fn windows(i: u32) -> Vec<Window> {
    let mut list: Vec<Window> = vec![(rect(1, TASKBAR), "Shell_TrayWnd", true)];
    if i < STARTS {
        list.push((rect(0xa0, WINDOW), "Notepad", false));
    }
    list.push((rect(0xb0, BROWSER), "Chrome_WidgetWin_1", false));
    list.push((rect(3, (0, 0, SIZE.0, SIZE.1)), "Progman", true));
    list
}

fn run() -> Report {
    let run = Run {
        size: SIZE,
        frames: FRAMES,
        picture: &picture,
        finger: &|_| None,
    };
    let listed = Listed {
        windows: &windows,
        input: &|_| None,
    };
    serve_listed(&run, &listed)
}

/// The last frame at which tile (`column`, `row`) showed the video once
/// its frame was committed, if it ever did.
fn last_shown(report: &Report, (column, row): (u32, u32)) -> Option<u32> {
    let i = (row * SIZE.0.div_ceil(TILE) + column) as usize;
    let last = report.looks.iter().rposition(|l| l.committed[i])?;
    // Looks start at frame 1.
    Some(last as u32 + 1)
}

#[test]
fn a_window_minimized_over_a_caret_goes_back_to_exact_whole_within_a_few_frames() {
    let report = run();
    // Inside the window; its right edge's ring, 8 pixels of the window; its
    // bottom edge's ring, 10 pixels; and the corner of both.
    let inside = last_shown(&report, (10, 8)).expect("the animation showed as video");
    let ring = [(21, 8), (10, 15), (21, 15)].map(|t| last_shown(&report, t));
    eprintln!(
        "minimized over a caret: the last place left the video at frame {inside}, its edge \
         ring at {ring:?}; the animation ended at {}; old pictures in {} frames; left {:?}",
        STARTS + STEPS,
        report.stale_frames,
        report.left
    );
    assert_eq!(
        ring,
        [Some(inside); 3],
        "the edge ring left the video with the rest of the window's last place"
    );
    assert!(
        inside <= STARTS + STEPS + EMPTY_WITHIN,
        "the last place showed the video until frame {inside}"
    );
    // The caret blinks on, exactly: nothing shows the video again.
    let end = (STARTS + STEPS + EMPTY_WITHIN) as usize;
    let later = report.looks[end..]
        .iter()
        .any(|l| l.committed.contains(&true));
    assert!(!later, "a tile showed the video after the window had gone");
    assert_eq!(report.stale_frames, 0, "a tile showed an old picture");
    assert_eq!(
        report.left.0, report.left.1,
        "a region left the video in another frame than its last exact pixels"
    );
    assert_eq!((report.shown_at_end, report.stale_at_end), (0, 0));
}
