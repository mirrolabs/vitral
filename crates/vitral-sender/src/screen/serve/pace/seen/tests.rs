// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::super::Changed;
use super::*;
use crate::motion::without;

/// A tablet's screen, the place a minimized window left, which the video
/// shows and refills, and the rows of its shadow's tail below it.
const SIZE: (u32, u32) = (2560, 1600);
const VIDEO: Rect = Rect::new(128, 288, 2304, 928);
const SHADOW: Rect = Rect::new(320, 1216, 1664, 64);
/// All that waits: from the window's top as it shrinks to the bottom.
const WAITS: Rect = Rect::new(0, 801, 2560, 799);
/// A tight frame: what a photograph's refill leaves of it is 8 rows.
const BUDGET: usize = 40_000;

/// A pace whose exact pixels cost what a photograph's do.
fn photo() -> Pace {
    let mut pace = Pace::default();
    pace.coded(2_500_000, 1_000_000);
    pace
}

/// Where no video shows in [`WAITS`], top rows first.
fn seen() -> Vec<Rect> {
    let mut parts = without(WAITS, VIDEO);
    parts.sort_by_key(|r| (r.y, r.x));
    parts
}

/// How many frames the rows of [`SHADOW`] take to go while the video's
/// place refills below it; `told` tells the pace where no video shows.
fn shadow_goes_in(told: bool) -> u32 {
    let mut pace = photo();
    let mut unsent = Changed::Area(WAITS);
    let mut rows = vec![false; SHADOW.h as usize];
    let mut frames = 0;
    while rows.iter().any(|&r| !r) {
        pace.seen(told.then(seen));
        // The refill goes below the video: every part of a band is sent.
        let sent = pace.frame(unsent, Some(SIZE), BUDGET, None, |r| vec![r]);
        for part in sent.first.iter().chain(&sent.parts.unwrap_or_default()) {
            if let Some(sent) = intersection(*part, SHADOW).filter(|s| s.w == SHADOW.w) {
                rows[(sent.y - SHADOW.y) as usize..][..sent.h as usize].fill(true);
            }
        }
        // The window still shrinks: what waits reaches up to it again.
        unsent = sent.later.and(Changed::Area(WAITS));
        frames += 1;
        assert!(frames < 500, "the shadow never went");
    }
    frames
}

#[test]
fn rows_below_a_refill_go_in_the_first_frame() {
    // Behind the bands of the refill, they wait for tens of frames.
    let waits = shadow_goes_in(false);
    assert!(waits > 20, "{waits} frames");
    assert_eq!(shadow_goes_in(true), 1);
}

#[test]
fn what_is_seen_takes_none_of_the_bands_pixels() {
    let mut pace = photo();
    pace.seen(Some(seen()));
    let sent = pace.frame(Changed::Area(WAITS), Some(SIZE), BUDGET, None, |r| vec![r]);
    let first: u64 = sent.first.iter().map(Rect::area).sum();
    assert_eq!(first, seen().iter().map(Rect::area).sum::<u64>());
    // The band is the frame's own, from the top, as without it.
    assert_eq!(sent.now, Changed::Area(Rect::new(0, 801, 2560, 8)));
}

#[test]
fn the_next_frame_starts_where_the_bytes_ran_out() {
    let mut pace = photo();
    let parts = vec![Rect::new(0, 0, 2560, 400), Rect::new(0, 800, 2560, 100)];
    let all = Changed::Area(Rect::new(0, 0, 2560, 1600));
    pace.seen(Some(parts.clone()));
    let sent = pace.frame(all, Some(SIZE), BUDGET, None, |r| vec![r]);
    assert_eq!(sent.first, parts);
    // The link's room ended 100 rows down the first part.
    pace.went(2560 * 100, false);
    pace.seen(Some(parts));
    let sent = pace.frame(all, Some(SIZE), BUDGET, None, |r| vec![r]);
    assert_eq!(
        sent.first,
        [
            Rect::new(0, 100, 2560, 300),
            Rect::new(0, 800, 2560, 100),
            Rect::new(0, 0, 2560, 100)
        ]
    );
    // All of it went: the next frame starts at the top again.
    pace.went(2560 * 500, true);
    pace.seen(Some(vec![Rect::new(0, 0, 2560, 400)]));
    let sent = pace.frame(all, Some(SIZE), BUDGET, None, |r| vec![r]);
    assert_eq!(sent.first, [Rect::new(0, 0, 2560, 400)]);
}

#[test]
fn more_than_a_frame_reads_goes_by_turns() {
    let mut pace = photo();
    let all = Rect::new(0, 0, 2560, 1600);
    let part = Rect::new(0, 0, 2560, 1200);
    pace.seen(Some(vec![part]));
    let first = pace.frame(Changed::Area(all), Some(SIZE), BUDGET, None, |r| vec![r]);
    assert_eq!(first.first, [Rect::new(0, 0, 2560, 512)]);
    pace.went(u64::from(SEEN_PIXELS), true);
    pace.seen(Some(vec![part]));
    let second = pace.frame(Changed::Area(all), Some(SIZE), BUDGET, None, |r| vec![r]);
    assert_eq!(second.first[0], Rect::new(0, 512, 2560, 512));
}

#[test]
fn a_change_that_fits_in_a_frame_has_nothing_seen_first() {
    let mut pace = Pace::default();
    pace.seen(Some(vec![SHADOW]));
    let sent = pace.frame(Changed::Area(SHADOW), Some(SIZE), usize::MAX, None, |r| {
        vec![r]
    });
    assert!(sent.first.is_empty());
    assert_eq!(sent.now, Changed::Area(SHADOW));
}
