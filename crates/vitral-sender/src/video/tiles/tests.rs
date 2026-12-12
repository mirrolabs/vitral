// SPDX-License-Identifier: AGPL-3.0-only

use super::refill::REFILL_STEP;
use super::*;

/// A frame of the sender: what may go back to exact, and the exact pixels
/// that go below the video, sent as the sender sends them; returns those.
fn frame(t: &mut Tiles, now: Instant) -> Vec<Rect> {
    let refill = t.settle(now);
    refill.iter().flat_map(|&r| t.outside(r)).collect()
}

#[test]
fn a_tile_that_moves_shows_the_video_with_those_around_it() {
    let now = Instant::now();
    let mut t = Tiles::new(320, 160); // 10 by 5 tiles
    t.moved(&[(5, 2)], now);
    assert!(t.shown[2 * 10 + 5] && t.shown[10 + 4] && t.shown[3 * 10 + 6]);
    assert!(!t.shown[2 * 10 + 7]);
    assert!(
        t.stale[2 * 10 + 5] && t.stale[2 * 10 + 4],
        "what moved, and what the video came over, are old below"
    );
    // Once the video shows there, only what moves again is old below.
    t.stale.fill(false);
    t.moved(&[(5, 2)], now);
    assert!(t.stale[2 * 10 + 5] && !t.stale[2 * 10 + 4]);
    // What changes beside them goes exactly; what changes under them
    // waits.
    let parts = t.outside(Rect::new(0, 64, 320, 32));
    assert_eq!(
        parts,
        vec![Rect::new(0, 64, 128, 32), Rect::new(224, 64, 96, 32)]
    );
    assert_eq!(t.bits().len(), 7);
}

#[test]
fn still_regions_get_their_exact_pixels_below_then_go_back_each_on_its_own() {
    let start = Instant::now();
    let mut t = Tiles::new(640, 320); // 200 tiles
                                      // Two tiles far apart moved: two regions.
    t.moved(&[(0, 0), (9, 4)], start);
    assert_eq!(t.regions().len(), 2);
    assert!(t.settle(start).is_empty(), "still moving");
    let later = start + SETTLE;
    // Both still: their exact pixels go below, whatever the mask says, and
    // once they went each region goes back to exact at once, the next frame.
    let sent = frame(&mut t, later);
    assert_eq!(
        sent,
        vec![Rect::new(0, 0, 64, 64), Rect::new(256, 96, 96, 96)]
    );
    assert!(!t.is_empty());
    frame(&mut t, later + Duration::from_millis(5));
    assert!(t.is_empty());
    // One still moving no longer holds the other back: the still region,
    // a taskbar that stopped, goes back while the other moves.
    t.moved(&[(0, 0), (9, 4)], later);
    t.moved(&[(9, 4)], later + SETTLE);
    assert_eq!(frame(&mut t, later + SETTLE), vec![Rect::new(0, 0, 64, 64)]);
    frame(&mut t, later + SETTLE + Duration::from_millis(5));
    assert!(!t.is_empty(), "the moving one still shows the video");
    assert!(!t.shown[0] && t.shown[4 * 20 + 9]);
}

#[test]
fn a_still_screen_s_exact_pixels_go_at_once_but_at_a_pace_while_something_moves() {
    let start = Instant::now();
    let tiles = |parts: Vec<Rect>| parts.iter().map(|r| r.w * r.h / 1024).sum::<u32>();
    // 200 tiles, 160 of them a window that moved and stands still.
    let window: Vec<(u32, u32)> = (0..15).flat_map(|c| (0..10).map(move |r| (c, r))).collect();
    let mut t = Tiles::new(640, 320);
    t.moved(&window, start);
    // Nothing else moves: all of it goes in the first frame.
    assert_eq!(tiles(t.settle(start + SETTLE)), 160);
    // While a tile apart from it moves, a tenth of a second's share of the
    // layer, 200 / 5, held at 60 % while that motion is young.
    let mut t = Tiles::new(640, 320);
    t.moved(&window, start);
    let first = start + SETTLE;
    t.moved(&[(19, 9)], first);
    assert_eq!(tiles(t.settle(first)), 24);
    // A frame that follows at once waits for its share.
    t.moved(&[(19, 9)], first + Duration::from_millis(5));
    assert_eq!(tiles(t.settle(first + Duration::from_millis(5))), 0);
}

#[test]
fn a_still_region_apart_from_a_film_goes_back_while_it_plays() {
    let start = Instant::now();
    let mut t = Tiles::new(640, 320);
    t.moved(&[(0, 0)], start);
    // A film plays in a tile far from the one that stopped.
    let at = start + SETTLE;
    t.moved(&[(5, 2)], at);
    // The tile, and those the video came over around it.
    assert_eq!(frame(&mut t, at), vec![Rect::new(0, 0, 64, 64)]);
    t.moved(&[(5, 2)], at + Duration::from_millis(5));
    frame(&mut t, at + Duration::from_millis(5));
    assert!(!t.shown[0], "back to exact while the film plays");
}

#[test]
fn a_region_that_still_moves_keeps_its_exact_pixels_back() {
    let start = Instant::now();
    let mut t = Tiles::new(640, 320);
    t.moved(&[(0, 0)], start);
    // Two tiles (64 px) away something keeps moving: once CARVE passes,
    // (0, 0) is no longer trapped in a 64 px double halo and carves back
    // to exact, while (1, 0) (32 px beside motion) stays video.
    let mut at = start + SETTLE;
    for _ in 0..8 {
        t.moved(&[(2, 0)], at);
        frame(&mut t, at);
        at += Duration::from_millis(50);
    }
    assert!(!t.shown[0], "64 px away from motion carves back to exact");
    assert!(t.shown[1], "32 px beside motion stays protected as video");
}

#[test]
fn parts_in_line_are_joined() {
    let mut parts = Vec::new();
    // Two rows of two tiles: one rectangle.
    for (x, y) in [(0, 0), (32, 0), (0, 32), (32, 32)] {
        push(&mut parts, Rect::new(x, y, 32, 32));
    }
    assert_eq!(parts, vec![Rect::new(0, 0, 64, 64)]);
    push(&mut parts, Rect::new(128, 32, 32, 32));
    assert_eq!(
        parts,
        vec![Rect::new(0, 0, 64, 64), Rect::new(128, 32, 32, 32)]
    );
}

#[test]
fn small_or_thin_changes_apart_from_the_video_go_exactly() {
    let t = Tiles::new(1280, 704); // 40 by 22 tiles
                                   // A taskbar band: two rows across the screen, thin.
    let band: Vec<(u32, u32)> = (0..40).flat_map(|c| [(c, 20), (c, 21)]).collect();
    assert!(t.worth_video(band).is_empty());
    // A tooltip: a few tiles.
    assert!(t.worth_video(vec![(5, 5), (6, 5), (5, 6)]).is_empty());
    // A window opening: a large block of tiles, kept as video.
    let window: Vec<(u32, u32)> = (10..20)
        .flat_map(|c| (4..12).map(move |r| (c, r)))
        .collect();
    assert_eq!(t.worth_video(window.clone()).len(), window.len());
}

#[test]
fn a_small_change_next_to_the_video_goes_with_it() {
    let start = Instant::now();
    let mut t = Tiles::new(1280, 704);
    let window: Vec<(u32, u32)> = (10..20)
        .flat_map(|c| (4..12).map(move |r| (c, r)))
        .collect();
    t.moved(&window, start);
    // A tile beside the video: the same way as the video, not in bands.
    assert_eq!(t.worth_video(vec![(21, 8)]), vec![(21, 8)]);
    // One far away goes exactly.
    assert!(t.worth_video(vec![(35, 18)]).is_empty());
}

#[test]
fn what_waits_to_go_around_the_video_does_not_keep_it_from_settling() {
    let start = Instant::now();
    let mut t = Tiles::new(640, 320); // 20 by 10 tiles
    let window: Vec<(u32, u32)> = (2..18).flat_map(|c| (2..8).map(move |r| (c, r))).collect();
    t.moved(&window, start);
    // While its exact pixels go below, what waits to be sent, a clock
    // changing in a corner joined with the tiles that go, spans the whole
    // layer, frame after frame.
    let mut at = start + SETTLE;
    for _ in 0..100 {
        t.settle(at);
        t.outside(Rect::new(0, 0, 640, 320));
        if t.is_empty() {
            break;
        }
        at += Duration::from_millis(16);
    }
    assert!(t.is_empty(), "the video went back to exact");
}

#[test]
fn a_still_band_goes_back_while_a_window_above_it_moves() {
    let start = Instant::now();
    let mut t = Tiles::new(640, 320); // 20 by 10 tiles
                                      // The whole screen changed (a window opening over it): one region.
    let all: Vec<(u32, u32)> = (0..20).flat_map(|c| (0..10).map(move |r| (c, r))).collect();
    t.moved(&all, start);
    // Then only the window, in the middle, goes on moving.
    let window: Vec<(u32, u32)> = (6..14).flat_map(|c| (2..6).map(move |r| (c, r))).collect();
    let mut at = start;
    while at < start + CARVE + Duration::from_millis(600) {
        at += Duration::from_millis(16);
        t.moved(&window, at);
        frame(&mut t, at);
    }
    // The band at the bottom, far from the window, is exact again; around
    // the window the video stays.
    assert!(
        (0..20).all(|c| !t.shown[9 * 20 + c]),
        "the bottom band went back"
    );
    assert!(t.shown[4 * 20 + 10], "the window still shows the video");
    assert!(t.shown[4 * 20 + 5], "and the tiles beside it");
}

#[test]
fn a_tile_the_video_reaches_keeps_what_waited_to_go_there() {
    let start = Instant::now();
    // 10 by 5 tiles. Something changed in tile (3, 2), to go exactly;
    // before it went, a motion beside it spread the video over it, which
    // held it back.
    let mut t = Tiles::new(320, 160);
    t.moved(&[(4, 2)], start);
    assert!(t.outside(Rect::new(96, 64, 32, 32)).is_empty());
    // Its exact pixels go below before it goes back to exact: else the
    // device kept its old picture there, with nothing waiting to go.
    let mut sent = Vec::new();
    let mut now = start + SETTLE;
    while !t.is_empty() && now < start + Duration::from_secs(10) {
        for r in t.settle(now) {
            sent.extend(t.outside(r));
        }
        now += REFILL_STEP;
    }
    assert!(t.is_empty());
    let covers = |r: &Rect| intersection(*r, Rect::new(96, 64, 32, 32)).is_some();
    assert!(sent.iter().any(covers), "{sent:?}");
}

#[test]
fn exact_pixels_put_off_to_a_later_frame_still_go_below_the_video() {
    let start = Instant::now();
    let mut t = Tiles::new(32, 32); // one tile
    t.moved(&[(0, 0)], start);
    let later = start + SETTLE;
    let refill = t.settle(later);
    assert_eq!(refill, vec![Rect::new(0, 0, 32, 32)]);
    // This frame did not send them: the link waited, or they were paced to
    // the next band. A frame later they still go below the video, not held
    // back under it as what changes there is.
    t.settle(later + Duration::from_millis(5));
    assert!(!t.is_empty(), "not before its exact pixels went");
    assert_eq!(t.outside(refill[0]), refill);
    // Only once they went does the video leave the tile.
    t.settle(later + Duration::from_millis(10));
    assert!(t.is_empty());
}

#[test]
fn a_tile_goes_back_to_exact_only_once_all_its_exact_pixels_went() {
    let start = Instant::now();
    let mut t = Tiles::new(48, 32); // a tile and half of one, in the layer
    t.moved(&[(0, 0), (1, 0)], start);
    let later = start + SETTLE;
    // Both go below at once: nothing else moves.
    assert_eq!(t.settle(later), vec![Rect::new(0, 0, 64, 32)]);
    let at = later + Duration::from_millis(5);
    // The band above went; the band below waits.
    t.outside(Rect::new(0, 0, 48, 16));
    t.settle(at + Duration::from_millis(5));
    assert!(!t.is_empty(), "half a tile went");
    // The rest, to the layer's edge: all of them went.
    t.outside(Rect::new(0, 16, 48, 16));
    t.settle(at + Duration::from_millis(10));
    assert!(t.is_empty());
}

#[test]
fn past_the_screen_nothing_waits_to_go() {
    let start = Instant::now();
    // A layer rounded up past a screen 40 pixels wide: its second tile is
    // on the screen for 8 columns only, which are all that ever go.
    let mut t = Tiles::new(48, 32);
    t.size = (40, 32);
    t.moved(&[(0, 0), (1, 0)], start);
    let later = start + SETTLE;
    t.settle(later);
    t.settle(later + Duration::from_millis(5));
    t.outside(Rect::new(0, 0, 40, 32));
    t.settle(later + Duration::from_millis(10));
    assert!(t.is_empty(), "the video stayed past the screen's edge");
}

/// The tiles a rectangle of the layer covers.
fn covered(r: Rect) -> Vec<(u32, u32)> {
    let columns = r.x / TILE..(r.x + r.w).div_ceil(TILE);
    columns
        .flat_map(|c| (r.y / TILE..(r.y + r.h).div_ceil(TILE)).map(move |row| (c, row)))
        .collect()
}

/// Frames 60 a second from `start` for `length`, the tiles that `changed`
/// gives at each instant moving, the sender's frames sending what they
/// refill at once. Returns the longest a tile showed the video after it
/// last changed: how long the video lingered over a still picture.
fn lingering(
    t: &mut Tiles,
    start: Instant,
    length: Duration,
    mut changed: impl FnMut(Duration) -> Vec<(u32, u32)>,
) -> Duration {
    let step = Duration::from_secs(1) / 60;
    let mut last = vec![None; t.shown.len()];
    let mut longest = Duration::ZERO;
    let mut at = Duration::ZERO;
    while at <= length {
        let now = start + at;
        let moved = changed(at);
        for &(c, r) in &moved {
            last[(r * t.columns + c) as usize] = Some(now);
        }
        t.moved(&moved, now);
        // Sent as the sender sends them: within the screen.
        let screen = Rect::new(0, 0, t.size.0, t.size.1);
        for r in t.settle(now) {
            if let Some(r) = intersection(r, screen) {
                t.outside(r);
            }
        }
        for (i, &shown) in t.shown.iter().enumerate() {
            if let (true, Some(changed)) = (shown, last[i]) {
                longest = longest.max(now - changed);
            }
        }
        at += step;
    }
    longest
}

#[test]
fn a_window_dragged_then_still_goes_back_to_exact_within_a_second() {
    // A phone's screen, 2340 by 1080, in a layer rounded up to 16.
    let mut t = Tiles::new(2352, 1088);
    t.size = (2340, 1080);
    // A window of 1000 by 700 dragged 1000 pixels a second for 1.2 s, as
    // video, then still: what it leaves behind, and then all of it, is
    // still. Each picture changes where it was and where it is.
    let window = |at: Duration| {
        let x = (at.min(Duration::from_millis(1200)).as_secs_f64() * 1000.0) as u32;
        Rect::new(x, 200, 1000, 700)
    };
    let step = Duration::from_secs(1) / 60;
    let drag = |at: Duration| {
        if at > Duration::from_millis(1200) {
            return Vec::new();
        }
        let mut tiles = covered(window(at.saturating_sub(step)));
        tiles.extend(covered(window(at)));
        tiles
    };
    let longest = lingering(&mut t, Instant::now(), Duration::from_secs(3), drag);
    assert!(t.is_empty(), "the video went back to exact");
    assert!(
        longest < Duration::from_millis(800),
        "the video lingered {longest:?} over what stood still"
    );
}

#[test]
fn a_whole_screen_that_stood_still_goes_back_within_a_second() {
    let mut t = Tiles::new(2352, 1088);
    t.size = (2340, 1080);
    let all = covered(Rect::new(0, 0, 2340, 1080));
    let once = |at: Duration| {
        if at.is_zero() {
            all.clone()
        } else {
            Vec::new()
        }
    };
    let longest = lingering(&mut t, Instant::now(), Duration::from_secs(3), once);
    assert!(t.is_empty());
    assert!(
        longest < Duration::from_millis(800),
        "the video lingered {longest:?} over a still screen"
    );
}

#[test]
fn restored_screen_around_playing_video_carves_back_quickly() {
    // A 2340x1080 screen restored at once (e.g. unminimizing a browser window)
    // while a 1280x736 video inside keeps playing at 25 fps or 60 fps.
    for fps in [25u32, 60u32] {
        let mut t = Tiles::new(2352, 1088);
        t.size = (2340, 1080);
        let start = Instant::now();
        let all = covered(Rect::new(0, 0, 2340, 1080));
        let video = covered(Rect::new(96, 224, 1280, 736));
        let step = Duration::from_secs(1) / fps;
        let screen = Rect::new(0, 0, t.size.0, t.size.1);
        t.moved(&all, start);
        let mut cleared_at = None;
        let mut at = Duration::ZERO;
        while at <= Duration::from_secs(2) {
            at += step;
            let now = start + at;
            t.moved(&video, now);
            for r in t.settle(now) {
                if let Some(r) = intersection(r, screen) {
                    t.outside(r);
                }
            }
            let away = t.away(now);
            let any_away_shown = t
                .shown
                .iter()
                .zip(&away)
                .any(|(&shown, &is_away)| shown && is_away);
            if !any_away_shown {
                cleared_at = Some(at);
                break;
            }
        }
        let cleared = cleared_at.expect("still tiles around video should clear");
        assert!(
            cleared < Duration::from_millis(750),
            "at {fps} fps, still tiles around playing video lingered {cleared:?}"
        );
        // The video box itself still shows the video layer.
        assert!(video
            .iter()
            .all(|&(c, r)| t.shown[(r * t.columns + c) as usize]));
    }
}

#[test]
fn sub_frame_ack_wakeups_during_active_motion_do_not_burst_refills() {
    let mut t = Tiles::new(2352, 1088);
    t.size = (2340, 1080);
    let start = Instant::now();
    let all = covered(Rect::new(0, 0, 2340, 1080));
    let animation = covered(Rect::new(96, 224, 1280, 736));
    let screen = Rect::new(0, 0, t.size.0, t.size.1);
    t.moved(&all, start);
    // Advance past SETTLE so static tiles around the animated area are eligible
    // to refill while the animation continues at 60 Hz.
    let mut now = start + SETTLE;
    t.moved(&animation, now);
    let first = t.settle(now);
    assert!(!first.is_empty(), "capture frame should emit refill tiles");
    for r in first {
        if let Some(r) = intersection(r, screen) {
            t.outside(r);
        }
    }
    // Receiver ACK wakeups arriving between 50-60 Hz captures without new
    // capture work (`piggyback = false`) must not emit extra standalone refill
    // commits while motion is active.
    assert!(t.settle_at(now + Duration::from_millis(5), true).is_empty());
    assert!(t
        .settle_at(now + Duration::from_millis(18), false)
        .is_empty());
    assert!(t
        .settle_at(now + Duration::from_millis(35), false)
        .is_empty());
    // The next 50 Hz capture frame (20 ms later) piggybacks the refill batch.
    now += Duration::from_millis(20);
    t.moved(&animation, now);
    let second = t.settle_at(now, true);
    assert!(
        !second.is_empty(),
        "50 Hz capture frame should piggyback refill"
    );
    for r in second {
        if let Some(r) = intersection(r, screen) {
            t.outside(r);
        }
    }
    // If no capture arrives for >= 50 ms, standalone refills still advance.
    assert!(
        !t.settle_at(now + Duration::from_millis(50), false)
            .is_empty(),
        "standalone refill should resume when capture pauses"
    );
}

#[test]
fn moving_again_cancels_pending_refill_and_keeps_tile_stale() {
    let mut t = Tiles::new(128, 128);
    let start = Instant::now();
    t.moved(&[(1, 1)], start);
    assert!(!t.settle(start + SETTLE).is_empty());
    let halo = 0; // (0, 0) is in the 3x3 halo around (1, 1) and now refilling.
    assert_ne!(t.filling[halo], 0);
    t.moved(&[(1, 1)], start + SETTLE + Duration::from_millis(10));
    assert_eq!(t.filling[halo], 0, "active video tile must not leak refill");
    assert!(t.stale[halo], "cancelled refill must stay marked stale");
}
