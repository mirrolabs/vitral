// SPDX-License-Identifier: AGPL-3.0-only
//! A selection rectangle drawn by a finger, and a page scrolled by one,
//! served before and after drags that are not scrolls go as video.

use std::time::Duration;

use vitral_proto::touch;

use super::{serve, Report, Run, FRAME};

/// Frames the finger is down for, from the frame it touches: a second.
const DRAG: u32 = 60;
/// Frames after it lifts.
const AFTER: u32 = 40;

/// A photograph's pixel: smooth gradients with fine grain.
fn photo(x: u32, y: u32) -> u32 {
    let grain = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77)).rotate_left(13);
    let n = (grain ^ (grain >> 15)) & 0x0f;
    let r = (x / 5 + n) & 0xff;
    let g = (y / 3 + 2 * n) & 0xff;
    let b = ((x + y) / 7 + n) & 0xff;
    (r << 16) | (g << 8) | b
}

/// The finger: touches at frame 1, moves from `from` to `to` over
/// [`DRAG`] frames, lifts.
fn finger(i: u32, from: (i32, i32), to: (i32, i32)) -> Option<(u8, i32, i32)> {
    let at = |k: i32| {
        let n = DRAG as i32 - 1;
        (
            from.0 + (to.0 - from.0) * k / n,
            from.1 + (to.1 - from.1) * k / n,
        )
    };
    match i {
        1 => Some((touch::DOWN, from.0, from.1)),
        i if i <= DRAG => {
            let (x, y) = at(i as i32 - 1);
            Some((touch::MOVE, x, y))
        }
        i if i == DRAG + 1 => {
            let (x, y) = at(DRAG as i32 - 1);
            Some((touch::UP, x, y))
        }
        _ => None,
    }
}

/// Where the finger starts and ends on a screen of `size`, for a selection.
fn corners((w, h): (u32, u32)) -> ((i32, i32), (i32, i32)) {
    let at = |fx: u32, fy: u32| ((w * fx / 100) as i32, (h * fy / 100) as i32);
    (at(15, 20), at(80, 85))
}

/// A desktop's photograph with a translucent selection rectangle from where
/// the finger touched to where it is, while it is down.
fn marquee(size: (u32, u32)) -> impl Fn(u32, &mut [u32]) {
    let (w, _) = size;
    let (from, to) = corners(size);
    move |i, out| {
        for (p, px) in out.iter_mut().enumerate() {
            *px = photo(p as u32 % w, p as u32 / w);
        }
        let Some((touch::MOVE, x, y)) = finger(i, from, to) else {
            return;
        };
        let (x0, y0, x1, y1) = (from.0 as u32, from.1 as u32, x as u32, y as u32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let px = &mut out[(y * w + x) as usize];
                *px = if x == x0 || x == x1 || y == y0 || y == y1 {
                    0x0033_99ff
                } else {
                    // A quarter of the selection's blue over the photograph.
                    let mix = |s: u32, c: u32| ((((*px >> s) & 0xff) * 3 + c) / 4) << s;
                    mix(16, 0x33) | mix(8, 0x99) | mix(0, 0xff)
                };
            }
        }
    }
}

/// A window of text over the photograph, scrolled up by the finger as it
/// moves, 8 pixels a frame, once past the system's slop of 24 pixels.
fn page(size: (u32, u32)) -> impl Fn(u32, &mut [u32]) {
    let (w, h) = size;
    let window = (w / 8, h / 10, w * 7 / 8, h * 9 / 10);
    move |i, out| {
        let offset = (8 * i.saturating_sub(1).min(DRAG - 1)).saturating_sub(24);
        for (p, px) in out.iter_mut().enumerate() {
            let (x, y) = (p as u32 % w, p as u32 / w);
            let inside = x >= window.0 && x < window.2 && y >= window.1 && y < window.3;
            *px = if !inside {
                photo(x, y)
            } else {
                let row = y - window.1 + offset;
                let (line, within) = (row / 24, row % 24);
                let word = (x / 9).wrapping_mul(0x2545_f491) ^ line.wrapping_mul(0x9e37_79b9);
                let stroke = (x.wrapping_mul(0x27d4_eb2d) ^ row.wrapping_mul(0x1656_67b1)) >> 9;
                let glyph = within > 5 && within < 18 && x % 9 < 7 && (word >> 7) % 5 != 0;
                let ink = glyph && stroke % 3 == 0;
                if ink {
                    0x0020_2020
                } else {
                    0x00ff_ffff
                }
            };
        }
    }
}

fn run_marquee(size: (u32, u32), new: bool) -> Report {
    let (from, to) = corners(size);
    let picture = marquee(size);
    let fingers = move |i| finger(i, from, to);
    let run = Run {
        size,
        frames: DRAG + AFTER,
        picture: &picture,
        finger: &fingers,
    };
    serve(&run, new)
}

fn run_scroll(size: (u32, u32), new: bool) -> Report {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let picture = page(size);
    let fingers = move |i| finger(i, (w / 2, h * 8 / 10), (w / 2, h * 8 / 10 - 8 * 59));
    let run = Run {
        size,
        frames: DRAG + AFTER,
        picture: &picture,
        finger: &fingers,
    };
    serve(&run, new)
}

#[test]
fn a_selection_drawn_by_a_finger_goes_as_video_within_a_few_frames() {
    let size = (640, 400);
    let before = run_marquee(size, false);
    let after = run_marquee(size, true);
    let soon = after.to_video.expect("video while the finger moves");
    assert!(soon <= FRAME * 5, "{soon:?}: {after:?}");
    assert!(
        before.to_video.is_none_or(|late| late > soon),
        "{before:?} against {after:?}"
    );
    assert!(
        after.exact * 2 < before.exact,
        "{before:?} against {after:?}"
    );
    // Once lifted, all goes back to exact; the photograph the selection
    // covered need not go again: the exact layer below never took the
    // selection.
    assert_eq!(after.shown_at_end, 0, "{after:?}");
    assert!(
        after.after * 2 < before.after,
        "{before:?} against {after:?}"
    );
}

#[test]
fn a_page_scrolled_by_a_finger_is_still_copied_exactly() {
    let size = (640, 400);
    let before = run_scroll(size, false);
    let after = run_scroll(size, true);
    assert!(after.copies >= DRAG / 2, "{after:?}");
    assert_eq!(after.video, 0, "{after:?}");
    assert_eq!(
        (after.exact, after.copies),
        (before.exact, before.copies),
        "{before:?} against {after:?}"
    );
}

/// The figures for the pull request, at 1920 by 1080.
#[test]
#[ignore = "slow: run with --release -- --ignored --nocapture drag_numbers"]
fn drag_numbers() {
    let size = (1920, 1080);
    let ms =
        |d: Option<Duration>| d.map_or("never".to_owned(), |d| format!("{} ms", d.as_millis()));
    for (name, run) in [
        ("selection", run_marquee as fn((u32, u32), bool) -> Report),
        ("scroll", run_scroll),
    ] {
        for new in [false, true] {
            let r = run(size, new);
            println!(
                "{name} {}: exact {} KB while down ({} frames over 150 KB), {} KB after; \
                 video {} pictures, ~{} KB; largest frame {} KB; to video {}; {} copies; \
                 {} tiles video at the end",
                if new { "after" } else { "before" },
                r.exact >> 10,
                r.heavy,
                r.after >> 10,
                r.video,
                r.video_bytes >> 10,
                r.largest >> 10,
                ms(r.to_video),
                r.copies,
                r.shown_at_end
            );
        }
    }
}
