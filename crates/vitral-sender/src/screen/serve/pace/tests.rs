// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use std::time::{Duration, Instant};

use super::super::focus::{Focus, LASTS};
use super::*;

#[test]
fn a_large_change_goes_in_bands_from_the_top() {
    let mut pace = Pace::default();
    let size = Some((2560, 1600));
    let area = Rect::new(0, 256, 2560, 1344);
    let (now, later) = pace.bands(Changed::Area(area), size, usize::MAX);
    assert_eq!(now, Changed::Area(Rect::new(0, 256, 2560, 200)));
    assert_eq!(later, Changed::Area(Rect::new(0, 456, 2560, 1144)));
    assert!(pace.idle());
    // A small change goes whole.
    let small = Rect::new(10, 10, 300, 200);
    assert_eq!(
        pace.bands(Changed::Area(small), size, usize::MAX),
        (Changed::Area(small), Changed::Nothing)
    );
}

#[test]
fn everything_goes_in_bands_once_the_screen_is_known() {
    let mut pace = Pace::default();
    let (now, later) = pace.bands(Changed::Everything, Some((1280, 720)), usize::MAX);
    assert_eq!(now, Changed::Area(Rect::new(0, 0, 1280, 400)));
    assert_eq!(later, Changed::Area(Rect::new(0, 400, 1280, 320)));
    // A new receiver, whose screen is not known yet, gets it all.
    assert_eq!(
        pace.bands(Changed::Everything, None, usize::MAX),
        (Changed::Everything, Changed::Nothing)
    );
}

#[test]
fn the_first_band_is_where_the_finger_is_then_below_then_above() {
    let mut pace = Pace::default();
    let finger = Message::Touch {
        output: 0,
        id: 1,
        phase: vitral_proto::touch::MOVE,
        x: 900,
        y: 1000,
        size: 0,
    };
    pace.input(&finger);
    let size = Some((2560, 1600));
    let band = |y, h| Changed::Area(Rect::new(0, y, 2560, h));
    let (now, later) = pace.bands(Changed::Everything, size, usize::MAX);
    assert_eq!(now, band(900, 200));
    assert_eq!(later, band(1100, 500));
    assert!(!pace.idle());
    // Below, band by band, then what was above.
    let mut sent = vec![now];
    let mut unsent = later;
    while unsent != Changed::Nothing {
        let (now, later) = pace.bands(unsent, size, usize::MAX);
        sent.push(now);
        unsent = later;
    }
    assert!(pace.idle());
    let rows: Vec<u32> = sent
        .iter()
        .map(|c| match c {
            Changed::Area(r) => r.y,
            _ => panic!("{c:?}"),
        })
        .collect();
    // The finger's band, the rows below it, and then the rows above it.
    assert_eq!(&rows[..4], &[900, 1100, 1300, 1500]);
    let covered: u32 = sent
        .iter()
        .map(|c| match c {
            Changed::Area(r) => r.h,
            _ => 0,
        })
        .sum();
    assert!(covered >= 1600, "{rows:?}");
    assert!(rows[4..].iter().all(|&y| y < 900), "{rows:?}");
}

#[test]
fn what_waits_above_goes_while_the_screen_keeps_changing_below() {
    let mut pace = Pace::default();
    pace.input(&Message::PointerMotion {
        output: 0,
        x: 0,
        y: 1000,
    });
    let size = Some((2560, 1600));
    // A video below the pointer changes every frame: the rows above,
    // the top edge among them, go within a few frames all the same.
    let video = Changed::Area(Rect::new(0, 900, 2560, 700));
    let mut unsent = Changed::Everything;
    let mut top = None;
    for frame in 0..8 {
        let (now, later) = pace.bands(unsent, size, usize::MAX);
        if let Changed::Area(r) = now {
            if r.y == 0 {
                top = top.or(Some(frame));
            }
        }
        unsent = later.and(video);
    }
    assert_eq!(top, Some(ABOVE_WAITS - 1));
}

#[test]
fn what_waits_below_goes_while_a_video_plays_where_the_pointer_is() {
    // A phone's screen; a video plays under the pointer, its area
    // changing every frame; the taskbar's clock, below it, changed once.
    let mut pace = Pace::default();
    pace.input(&Message::PointerMotion {
        output: 0,
        x: 600,
        y: 500,
    });
    let size = Some((2340, 1080));
    let video = Changed::Area(Rect::new(96, 192, 1152, 736));
    let clock = Rect::new(2176, 1024, 64, 56);
    let mut unsent = video.and(Changed::Area(clock));
    let mut went = None;
    for frame in 0..60 {
        let (now, later) = pace.bands(unsent, size, usize::MAX);
        if let Changed::Area(r) = now {
            if intersection(r, clock) == Some(clock) {
                went = Some(frame);
                break;
            }
        }
        unsent = later.and(video);
    }
    // Within four turns of what waits, a quarter of a second at 60
    // frames a second, not once the video stops.
    let went = went.expect("the clock never went");
    assert!(went < 4 * ABOVE_WAITS, "{went}");
}

#[test]
fn what_waits_above_fits_a_screen_that_shrank() {
    let mut pace = Pace::default();
    pace.input(&Message::PointerMotion {
        output: 0,
        x: 0,
        y: 1000,
    });
    let (_, later) = pace.bands(Changed::Everything, Some((2560, 1600)), usize::MAX);
    assert_eq!(later, Changed::Area(Rect::new(0, 1100, 2560, 500)));
    // The rows above wait; the screen then takes a smaller size.
    let small = Changed::Area(Rect::new(0, 0, 100, 100));
    let (_, rest) = pace.bands(small, Some((1280, 800)), usize::MAX);
    assert_eq!(rest, Changed::Area(Rect::new(0, 0, 1280, 800)));
    assert!(pace.idle());
}

#[test]
fn with_nothing_below_the_finger_the_rows_above_come_next() {
    let mut pace = Pace::default();
    pace.input(&Message::PointerMotion {
        output: 0,
        x: 0,
        y: 1590,
    });
    let (now, later) = pace.bands(Changed::Everything, Some((2560, 1600)), usize::MAX);
    assert_eq!(now, Changed::Area(Rect::new(0, 1400, 2560, 200)));
    assert_eq!(later, Changed::Area(Rect::new(0, 0, 2560, 1400)));
    assert!(pace.idle());
}

#[test]
fn a_band_holds_what_the_frame_may_carry() {
    let mut pace = Pace::default();
    let size = Some((2560, 1600));
    // A photograph costs 3 bytes a pixel; 40 kB a frame take 5 rows of
    // it, fewer than the least band: 8 rows go.
    pace.coded(3 * 2560 * 100, 2560 * 100);
    let (now, _) = pace.bands(Changed::Everything, size, 40_000);
    assert_eq!(now, Changed::Area(Rect::new(0, 0, 2560, 8)));
    // Text costs a tenth of a byte a pixel: 40 kB take 156 rows.
    let mut pace = Pace::default();
    pace.coded(2560 * 100 / 10, 2560 * 100);
    let (now, _) = pace.bands(Changed::Everything, size, 40_000);
    assert_eq!(now, Changed::Area(Rect::new(0, 0, 2560, 156)));
    // A small change goes whole, however tight the budget.
    let small = Changed::Area(Rect::new(0, 0, 100, 100));
    assert_eq!(pace.bands(small, size, 10).0, small);
}

/// Everything sent, frame by frame, until nothing waits: what goes first
/// and the band of each frame.
fn frames(pace: &mut Pace, focus: Option<Rect>, budget: usize) -> Vec<Frame> {
    let size = Some((2560, 1600));
    let mut unsent = Changed::Everything;
    let mut sent = Vec::new();
    while unsent != Changed::Nothing || !pace.idle() {
        let frame = pace.frame(unsent, size, budget, focus, |r| vec![r]);
        unsent = frame.later;
        sent.push(frame);
        assert!(sent.len() < 100);
    }
    sent
}

fn pixels(frame: &Frame) -> u64 {
    let band = match frame.now {
        Changed::Area(r) => r.area(),
        _ => 0,
    };
    band + frame.first.iter().map(Rect::area).sum::<u64>()
}

#[test]
fn a_click_at_the_bottom_right_goes_first_within_the_frame() {
    // A whole screen changes, the pointer on a menu at the bottom right.
    let mut pace = Pace::default();
    pace.input(&Message::PointerMotion {
        output: 0,
        x: 2400,
        y: 1500,
    });
    let menu = Rect::new(2272, 1372, 288, 228);
    let sent = frames(&mut pace, Some(menu), usize::MAX);
    // The menu goes first, in the first frame; the band after it.
    assert_eq!(sent[0].first, vec![menu]);
    assert!(pixels(&sent[0]) <= u64::from(MOST_PIXELS), "{:?}", sent[0]);
    let Changed::Area(band) = sent[0].now else {
        panic!("{:?}", sent[0]);
    };
    assert_eq!((band.x, band.w), (0, 2560));
    // Every frame stays within the budget; the whole screen goes.
    assert!(sent.iter().all(|f| pixels(f) <= u64::from(MOST_PIXELS)));
    let rows: u32 = sent
        .iter()
        .map(|f| match f.now {
            Changed::Area(r) => r.h,
            _ => 0,
        })
        .sum();
    assert!(rows >= 1600, "{sent:?}");
}

#[test]
fn a_focus_larger_than_its_share_sends_the_rows_around_the_finger() {
    let mut pace = Pace::default();
    pace.input(&Message::PointerMotion {
        output: 0,
        x: 1000,
        y: 900,
    });
    // A tight frame: 40 kB at half a byte a pixel, 80 000 pixels, of which
    // the focus takes three quarters.
    let focus = Rect::new(800, 600, 400, 600);
    let frame = pace.frame(
        Changed::Everything,
        Some((2560, 1600)),
        40_000,
        Some(focus),
        |r| vec![r],
    );
    assert_eq!(frame.first, vec![Rect::new(800, 825, 400, 150)]);
    // The rest of it goes first in the next frames, below the finger's
    // rows, then above them, though nothing more changed there.
    let size = Some((2560, 1600));
    let mut unsent = frame.later;
    let mut parts = Vec::new();
    for _ in 0..3 {
        let frame = pace.frame(unsent, size, 40_000, None, |r| vec![r]);
        parts.push(frame.first);
        unsent = frame.later;
    }
    assert_eq!(parts[0], vec![Rect::new(800, 975, 400, 150)]);
    assert_eq!(
        parts[1],
        vec![Rect::new(800, 1125, 400, 75), Rect::new(800, 750, 400, 75)]
    );
    assert_eq!(parts[2], vec![Rect::new(800, 600, 400, 150)]);
    // Once the focus ends, nothing of it waits.
    pace.unfocus();
    let frame = pace.frame(unsent, size, 40_000, None, |r| vec![r]);
    assert!(frame.first.is_empty());
}

#[test]
fn with_no_input_the_order_is_as_before() {
    let mut paced = Pace::default();
    let mut before = Pace::default();
    for pace in [&mut paced, &mut before] {
        pace.input(&Message::PointerMotion {
            output: 0,
            x: 0,
            y: 700,
        });
    }
    let size = Some((2560, 1600));
    let mut unsent = Changed::Everything;
    let mut old = Changed::Everything;
    for _ in 0..20 {
        let frame = paced.frame(unsent, size, 300_000, None, |r| vec![r]);
        let (now, later) = before.bands(old, size, 300_000);
        assert!(frame.first.is_empty());
        assert_eq!((frame.now, frame.later), (now, later));
        unsent = frame
            .later
            .and(Changed::Area(Rect::new(0, 1200, 2560, 400)));
        old = later.and(Changed::Area(Rect::new(0, 1200, 2560, 400)));
    }
}

#[test]
fn a_change_that_fits_in_a_frame_goes_whole_focus_or_not() {
    let mut pace = Pace::default();
    let small = Changed::Area(Rect::new(0, 0, 400, 300));
    let focus = Some(Rect::new(100, 100, 100, 100));
    let frame = pace.frame(small, Some((2560, 1600)), usize::MAX, focus, |r| vec![r]);
    assert_eq!(
        frame,
        Frame {
            first: Vec::new(),
            now: small,
            later: Changed::Nothing,
            parts: Some(vec![Rect::new(0, 0, 400, 300)]),
        }
    );
}

#[test]
fn what_goes_as_video_under_the_focus_leaves_the_frame_to_the_bands() {
    // The focus is over a video: none of it goes exactly, and the band
    // takes the whole frame.
    let mut pace = Pace::default();
    let video = Rect::new(1000, 1000, 256, 256);
    let frame = pace.frame(
        Changed::Everything,
        Some((2560, 1600)),
        usize::MAX,
        Some(video),
        |r| crate::motion::without(r, video),
    );
    assert!(frame.first.is_empty());
    assert_eq!(frame.now, Changed::Area(Rect::new(0, 0, 2560, 200)));
}

#[test]
fn the_focus_decays_and_the_order_is_as_before() {
    let start = Instant::now();
    let mut focus = Focus::default();
    let mut pace = Pace::default();
    let click = Message::PointerMotion {
        output: 0,
        x: 2400,
        y: 1500,
    };
    focus.input(&click, start);
    pace.input(&click);
    let area = focus.area(start).expect("a focus");
    assert!(intersection(area, Rect::new(2400, 1500, 1, 1)).is_some());
    let size = Some((2560, 1600));
    let frame = pace.frame(Changed::Everything, size, usize::MAX, Some(area), |r| {
        vec![r]
    });
    assert_eq!(frame.first.len(), 1);
    // Without input for longer than it lasts: no focus, bands only.
    let late = start + LASTS + Duration::from_millis(1);
    assert_eq!(focus.area(late), None);
    let mut fresh = Pace::default();
    fresh.input(&click);
    let frame = fresh.frame(
        Changed::Everything,
        size,
        usize::MAX,
        focus.area(late),
        |r| vec![r],
    );
    assert!(frame.first.is_empty());
    assert_eq!(frame.now, Changed::Area(Rect::new(0, 1400, 2560, 200)));
}

#[test]
fn the_taskbar_below_a_video_gets_its_turn_while_the_hand_acts() {
    // A phone's screen; an animation plays under the pointer, which keeps
    // moving over it, so that the focus has new changes every frame; the
    // taskbar's clock, below it, changed once. A tight frame: 60 kB.
    let size = Some((2340, 1080));
    let video = Rect::new(96, 192, 1152, 736);
    let clock = Rect::new(2176, 1024, 64, 56);
    // How many frames the clock's rows take to go, all of them.
    let clock_waits = |focus: Option<Rect>, goes_as_video: bool| {
        let mut pace = Pace::default();
        pace.input(&Message::PointerMotion {
            output: 0,
            x: 600,
            y: 500,
        });
        let outside = |r: Rect| {
            if goes_as_video {
                crate::motion::without(r, video)
            } else {
                vec![r]
            }
        };
        let mut unsent = Changed::Area(video).and(Changed::Area(clock));
        let mut rows = vec![false; clock.h as usize];
        let mut frames = 0;
        while rows.iter().any(|&r| !r) {
            let frame = pace.frame(unsent, size, 60_000, focus, outside);
            if let Changed::Area(r) = frame.now {
                if let Some(sent) = intersection(r, clock).filter(|s| s.w == clock.w) {
                    for y in sent.y..sent.y + sent.h {
                        rows[(y - clock.y) as usize] = true;
                    }
                }
            }
            unsent = frame.later.and(Changed::Area(video));
            frames += 1;
            assert!(frames < 200, "the clock never went");
        }
        frames
    };
    let focus = Some(Rect::new(472, 372, 256, 256));
    let alone = clock_waits(None, false);
    // The video under the pointer goes as video: nothing changes.
    assert_eq!(clock_waits(focus, true), clock_waits(None, true));
    // Sent exactly, the focus takes most of each frame: the bands below
    // still get their turns, within a few times as many frames.
    let exact = clock_waits(focus, false);
    assert!(
        exact <= 4 * alone,
        "{exact} frames, {alone} without a focus"
    );
}

#[test]
fn clear_waiting_resets_above_rows_after_full_area_copy() {
    let mut pace = Pace::default();
    let size = Some((2560, 1600));
    pace.input(&Message::PointerMotion {
        output: 0,
        x: 500,
        y: 800,
    });
    let frame = pace.frame(Changed::Everything, size, usize::MAX, None, |r| vec![r]);
    assert!(!pace.idle(), "rows above focus should be queued");
    assert!(frame.later != Changed::Nothing);
    assert_eq!(
        pace.waiting(frame.later, size),
        Some(Rect::new(0, 0, 2560, 1600))
    );
    pace.clear_waiting();
    assert!(pace.idle());
    assert_eq!(pace.waiting(Changed::Nothing, size), None);
}

#[test]
fn compact_packed_cost_allows_larger_bands_within_budget() {
    let mut pace = Pace::default();
    // Before measurements, stays at the conservative MOST_PIXELS cap.
    assert_eq!(pace.most_pixels(usize::MAX), MOST_PIXELS);
    // Low measured cost (e.g. Encoding::Packed at 0.04 B/px) raises the cap
    // so full-screen video-to-exact refills drain in ~3 frames instead of 8+.
    pace.coded(4_000, 100_000);
    assert_eq!(pace.most_pixels(usize::MAX), PACKED_MOST_PIXELS);
    // Still strictly obeys a tight link byte budget.
    assert_eq!(pace.most_pixels(4_000), 100_000);
}

mod turns;
mod video;
mod whole;
