// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super::super`]: bands that go as video, and what the watch
//! found behind the screen.

use super::*;
use crate::motion::without;

/// A tablet's screen.
const SIZE: Option<(u32, u32)> = Some((2560, 1600));
/// A frame of 64 000 pixels at the first cost of a pixel: bands of 25
/// rows of the whole width.
const TIGHT: usize = 32_000;

/// A pace whose device's pointer is at row `y`.
fn pointer_at(y: i32) -> Pace {
    let mut pace = Pace::default();
    pace.input(&Message::PointerMotion { output: 0, x: 0, y });
    pace
}

/// Marks the rows of `area` that `parts` cover whole.
fn mark(rows: &mut [bool], area: Rect, parts: &[Rect]) {
    for part in parts {
        if let Some(sent) = intersection(*part, area).filter(|s| s.w == area.w) {
            for y in sent.y..sent.y + sent.h {
                rows[(y - area.y) as usize] = true;
            }
        }
    }
}

#[test]
fn a_band_all_as_video_takes_no_frame() {
    // A video plays under the pointer, its tiles shown as video, its area
    // changing every frame; the top of the screen stood still and its exact
    // pixels wait to go below the video. Before, the band at the pointer
    // took each frame, sending nothing, and the top went 25 rows every
    // eight frames: some 90 frames, a second and a half, for its 256 rows.
    let video = Rect::new(0, 320, 2560, 960);
    let top = Rect::new(0, 0, 2560, 256);
    let outside = |r: Rect| without(r, video);
    let mut pace = pointer_at(800);
    let mut unsent = Changed::Area(top).and(Changed::Area(video));
    let mut rows = vec![false; top.h as usize];
    let mut frames = 0;
    while rows.iter().any(|&r| !r) {
        let frame = pace.frame(unsent, SIZE, TIGHT, None, outside);
        let parts = frame.parts.unwrap_or_default();
        assert!(parts.iter().all(|p| intersection(*p, video).is_none()));
        mark(&mut rows, top, &parts);
        unsent = frame.later.and(Changed::Area(video));
        frames += 1;
        assert!(frames < 200, "the top never went");
    }
    assert!(frames <= 16, "{frames} frames for the top's 256 rows");
}

#[test]
fn a_band_that_goes_as_video_in_part_fills_the_frame_budget() {
    // When half of each band is covered by video, `frame` accumulates exact
    // parts from consecutive bands until the frame's pixel budget is filled
    // without exceeding `most_pixels`, rather than stopping after one partial
    // band and starving the rest of the screen.
    let video = Rect::new(0, 0, 1280, 1600);
    let mut pace = Pace::default();
    let frame = pace.frame(Changed::Everything, SIZE, TIGHT, None, |r| {
        without(r, video)
    });
    let parts = frame.parts.expect("parts");
    let exact_px: u64 = parts.iter().map(Rect::area).sum();
    assert!(
        parts.len() >= 2,
        "accumulates past first partial band: {parts:?}"
    );
    assert!(
        exact_px > 1280 * 25 && exact_px <= u64::from(pace.most_pixels(TIGHT)),
        "exact_px={exact_px} budget={}",
        pace.most_pixels(TIGHT)
    );
    assert!(parts.iter().all(|p| intersection(*p, video).is_none()));
}

#[test]
fn what_the_watch_finds_behind_goes_first_in_the_next_frame() {
    // A large change goes in bands from the pointer at the bottom; a tile
    // at the top, found behind the screen, waits above them.
    let late = Rect::new(384, 0, 64, 64);
    let mut waits = pointer_at(1500);
    let mut found = pointer_at(1500);
    let all = |r: Rect| vec![r];
    let mut unsent = [Changed::Everything; 2];
    for (pace, unsent) in [&mut waits, &mut found].into_iter().zip(&mut unsent) {
        let frame = pace.frame(*unsent, SIZE, TIGHT, None, all);
        assert!(frame.first.is_empty());
        *unsent = frame.later;
    }
    found.resend(late);
    let frame = waits.frame(unsent[0], SIZE, TIGHT, None, all);
    assert!(
        frame.first.is_empty(),
        "it waits for the turn of the rows above"
    );
    let frame = found.frame(unsent[1], SIZE, TIGHT, None, all);
    assert_eq!(frame.first, vec![late]);
    // Once gone, it does not go first again.
    let frame = found.frame(frame.later, SIZE, TIGHT, None, all);
    assert!(frame.first.is_empty());
}

#[test]
fn what_is_found_behind_goes_first_in_rows_that_fit() {
    // A wide area found behind goes first from its top rows, the rest in
    // the next frames.
    let late = Rect::new(0, 0, 2560, 64);
    let mut pace = pointer_at(1500);
    let all = |r: Rect| vec![r];
    let frame = pace.frame(Changed::Everything, SIZE, TIGHT, None, all);
    pace.resend(late);
    let mut unsent = frame.later;
    let mut rows = vec![false; late.h as usize];
    for _ in 0..4 {
        let frame = pace.frame(unsent, SIZE, TIGHT, None, all);
        mark(&mut rows, late, &frame.first);
        unsent = frame.later;
    }
    assert!(rows.iter().all(|&r| r), "{rows:?}");
}

#[test]
fn a_screen_covered_by_video_drains_in_one_frame_with_tight_budget() {
    // A full-screen change completely covered by the video layer must drain in
    // one pace.frame() call even under a tight 25-row band budget (64 bands),
    // rather than leaving unsent bands behind for empty follow-up commits.
    let mut pace = pointer_at(500);
    let frame = pace.frame(Changed::Everything, SIZE, TIGHT, None, |_| Vec::new());
    assert_eq!(frame.parts, Some(Vec::new()));
    assert_eq!(frame.later, Changed::Nothing);
    assert!(pace.idle());
}

#[test]
fn top_strip_does_not_starve_when_focus_is_at_the_taskbar() {
    // Reproduces a taskbar-click app switch while video plays in the center:
    // pointer is at the bottom (y=1552), so `below` is empty. Previously
    // `bands_of` reset `waited = 0` on every frame and partial video bands
    // stopped `frame()`, starving the top 128 rows for >1.2 s.
    let video = Rect::new(0, 128, 1888, 1216);
    let top = Rect::new(0, 0, 2560, 128);
    let outside = |r: Rect| without(r, video);
    let mut pace = pointer_at(1552);
    let mut unsent = Changed::Area(Rect::new(0, 0, 2560, 1552));
    let mut rows = vec![false; top.h as usize];
    let mut frames = 0;
    while rows.iter().any(|&r| !r) {
        let frame = pace.frame(unsent, SIZE, 256_000, None, outside);
        let parts = frame.parts.unwrap_or_default();
        mark(&mut rows, top, &parts);
        // Video + bottom edge keep changing every frame.
        unsent = frame
            .later
            .and(Changed::Area(Rect::new(0, 128, 2560, 1424)));
        frames += 1;
        assert!(frames < 40, "top strip starved past {frames} frames");
    }
    assert!(frames <= 8, "top strip took {frames} frames");
}

#[test]
fn bottom_strip_below_video_clears_promptly_after_top_tab_switch() {
    // Reproduces switching tabs at the top (y=42) onto a page with a center
    // video (32,310 1746x982) and non-video sidebar/bottom strips: the bottom
    // horizontal band of the previous tab must clear within a few frames.
    let video = Rect::new(32, 310, 1746, 982);
    let bottom = Rect::new(0, 1292, 2560, 308);
    let outside = |r: Rect| without(r, video);
    let mut pace = pointer_at(42);
    // Simulate learned packed desktop cost (unlocked now even while video plays).
    pace.coded(10_000, 200_000);
    let mut unsent = Changed::Everything;
    let mut rows = vec![false; bottom.h as usize];
    let mut frames = 0;
    while rows.iter().any(|&r| !r) {
        let frame = pace.frame(unsent, SIZE, 120_000, None, outside);
        let parts = frame.parts.unwrap_or_default();
        mark(&mut rows, bottom, &parts);
        // Video area keeps changing every frame.
        unsent = frame.later.and(Changed::Area(video));
        frames += 1;
        assert!(frames < 40, "bottom strip starved past {frames} frames");
    }
    assert!(frames <= 8, "bottom strip took {frames} frames");
}
