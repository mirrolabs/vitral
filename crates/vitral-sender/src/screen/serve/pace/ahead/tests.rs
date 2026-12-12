// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::super::Changed;
use super::*;

/// A phone's screen, the place a minimized window left, which the video
/// shows, and the strip of the taskbar and of the shadow above it.
const SIZE: (u32, u32) = (2340, 1080);
const WINDOW: Rect = Rect::new(0, 64, 2272, 896);
const STRIP: Rect = Rect::new(0, 960, 2340, 120);
/// A tight frame: what a photograph's refill leaves of it is 8 rows.
const BUDGET: usize = 40_000;

/// The tiles `area` reaches, in rows then columns.
fn tiles(area: Rect) -> Vec<(u32, u32)> {
    let rows = area.y / TILE..(area.y + area.h).div_ceil(TILE);
    let columns = area.x / TILE..(area.x + area.w).div_ceil(TILE);
    rows.flat_map(|r| columns.clone().map(move |c| (c, r)))
        .collect()
}

fn in_window((c, r): (u32, u32)) -> bool {
    intersection(Rect::new(c * TILE, r * TILE, TILE, TILE), WINDOW).is_some()
}

/// A pace whose exact pixels cost what a photograph's do.
fn photo() -> Pace {
    let mut pace = Pace::default();
    pace.coded(2_500_000, 1_000_000);
    pace
}

/// One frame of `unsent` with no focus, all of it exact.
fn frame(pace: &mut Pace, unsent: Changed, budget: usize) -> super::super::Frame {
    pace.frame(unsent, Some(SIZE), budget, None, |r| vec![r])
}

/// How many frames the rows of [`STRIP`] take to go, all of them, while
/// the exact pixels of [`WINDOW`] go below the video in bands; `known`
/// tells the pace of the strip's tiles before the first frame.
fn strip_goes_in(known: bool) -> u32 {
    let mut pace = photo();
    if known {
        pace.ahead(&tiles(STRIP), in_window, SIZE);
    }
    let mut unsent = Changed::Area(WINDOW.union(STRIP));
    let mut rows = vec![false; STRIP.h as usize];
    let mut frames = 0;
    while rows.iter().any(|&r| !r) {
        let sent = frame(&mut pace, unsent, BUDGET);
        let band = sent.parts.unwrap_or_default();
        for part in sent.first.iter().chain(&band) {
            if let Some(sent) = intersection(*part, STRIP).filter(|s| s.w == STRIP.w) {
                rows[(sent.y - STRIP.y) as usize..][..sent.h as usize].fill(true);
            }
        }
        unsent = sent.later;
        frames += 1;
        assert!(frames < 500, "the strip never went");
    }
    frames
}

#[test]
fn tiles_outside_the_video_join_in_rectangles() {
    // The window's place shows the video: its tiles are left out, and the
    // column right of it joins row by row.
    let ring = WINDOW.union(STRIP);
    assert_eq!(
        areas(&tiles(ring), in_window, SIZE),
        [Rect::new(2272, 64, 68, 896), Rect::new(0, 960, 2340, 120)]
    );
    // Tiles past the screen's edge are cut to it, or left out.
    assert_eq!(
        areas(&[(72, 33), (73, 33), (80, 33), (0, 40)], |_| false, SIZE),
        [Rect::new(2304, 1056, 36, 24)]
    );
}

#[test]
fn a_strip_that_changed_below_a_refill_goes_in_the_next_frame() {
    // Joined with the window's place in one rectangle, the strip waits for
    // the bands to come down to it.
    let waits = strip_goes_in(false);
    assert!(waits > 20, "{waits} frames");
    assert_eq!(strip_goes_in(true), 1);
}

#[test]
fn a_small_change_goes_first_then_the_bands_as_before() {
    let mut pace = photo();
    let clock = Rect::new(2176, 1024, 64, 32);
    pace.ahead(&tiles(clock), |_| false, SIZE);
    let all = Changed::Area(Rect::new(0, 0, 2340, 1080));
    let sent = frame(&mut pace, all, BUDGET);
    assert_eq!(sent.first, [clock]);
    // The band is the frame's own, from the top.
    assert_eq!(sent.now, Changed::Area(Rect::new(0, 0, 2340, 8)));
    // Once gone, nothing goes ahead again.
    let sent = frame(&mut pace, sent.later, BUDGET);
    assert!(sent.first.is_empty());
}

#[test]
fn a_large_change_is_not_sent_ahead() {
    let mut pace = photo();
    // A page shown: more than a strip, and all of it where the device
    // shows the exact screen.
    pace.ahead(&tiles(WINDOW), |_| false, SIZE);
    let sent = frame(&mut pace, Changed::Area(WINDOW), BUDGET);
    assert!(sent.first.is_empty());
    // What the video shows is no change to send ahead, however small.
    pace.ahead(&tiles(STRIP), |_| true, SIZE);
    let sent = frame(&mut pace, Changed::Area(WINDOW), BUDGET);
    assert!(sent.first.is_empty());
}

#[test]
fn what_does_not_fit_ahead_goes_in_the_next_frames() {
    let mut pace = photo();
    // Two strips, each within what goes ahead, told a frame apart.
    let top = Rect::new(0, 0, 2340, 128);
    pace.ahead(&tiles(top), |_| false, SIZE);
    pace.ahead(&tiles(STRIP), |_| false, SIZE);
    let all = Changed::Area(Rect::new(0, 0, 2340, 1080));
    let first = frame(&mut pace, all, BUDGET);
    let ahead: u64 = first.first.iter().map(Rect::area).sum();
    assert!(ahead <= u64::from(AHEAD_PIXELS), "{ahead} pixels");
    assert_eq!(first.first[0], top);
    let second = frame(&mut pace, first.later, BUDGET);
    let parts = first.first[1..].iter().chain(&second.first);
    assert_eq!(parts.map(|r| r.h).sum::<u32>(), STRIP.h);
}

#[test]
fn a_change_that_fits_in_a_frame_leaves_nothing_ahead() {
    let mut pace = Pace::default();
    pace.ahead(&tiles(STRIP), |_| false, SIZE);
    let sent = frame(&mut pace, Changed::Area(STRIP), usize::MAX);
    assert!(sent.first.is_empty());
    assert_eq!(sent.now, Changed::Area(STRIP));
    // Nothing of it is left to go ahead of a later large change.
    let all = Changed::Area(Rect::new(0, 0, 2340, 1080));
    let sent = frame(&mut pace, all, BUDGET);
    assert!(sent.first.is_empty());
}

#[test]
fn while_frames_go_whole_nothing_goes_ahead() {
    let mut pace = Pace::default();
    pace.set_whole(Some(1 << 20));
    pace.ahead(&tiles(STRIP), |_| false, SIZE);
    pace.set_whole(None);
    let all = Changed::Area(Rect::new(0, 0, 2340, 1080));
    assert!(frame(&mut pace, all, BUDGET).first.is_empty());
}
