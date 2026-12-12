// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

/// Rows `top..top + height` changed between columns `left..left + width`.
pub(super) fn changed(
    screen_h: u32,
    (left, top, width, height): (u32, u32, u32, u32),
) -> Vec<Option<(u32, u32)>> {
    (0..screen_h)
        .map(|y| (y >= top && y < top + height).then_some((left, left + width - 1)))
        .collect()
}

/// Plays `pictures` pictures at `fps` from `start`, each changing `area`.
pub(super) fn play(
    motion: &mut Motion,
    start: Instant,
    fps: u32,
    pictures: u32,
    area: (u32, u32, u32, u32),
) -> Instant {
    let rows = changed(motion.height, area);
    let step = Duration::from_secs(1) / fps;
    let mut at = start;
    for _ in 0..pictures {
        motion.picture(at, &rows);
        at += step;
    }
    at
}

#[test]
fn a_video_is_found_within_a_second() {
    let mut motion = Motion::new(1920, 1080);
    let start = Instant::now();
    let at = play(&mut motion, start, 30, 12, (100, 200, 640, 360));
    assert!(!motion.playing(at), "not yet: under half a second");
    let at = play(&mut motion, at, 30, 15, (100, 200, 640, 360));
    assert!(motion.playing(at), "within a second");
    let at = play(&mut motion, at, 30, 10, (100, 200, 640, 360));
    assert!(motion.playing(at), "still playing");
}

#[test]
fn slow_or_small_changes_are_not_video() {
    let mut motion = Motion::new(1920, 1080);
    let start = Instant::now();
    // A clock that changes once a second, a cursor-sized animation.
    let at = play(&mut motion, start, 1, 5, (1800, 0, 100, 20));
    assert!(!motion.playing(at));
    let at = play(&mut motion, at, 30, 60, (500, 500, 48, 48));
    assert!(!motion.playing(at));
    // A large area, but at a few pictures a second.
    let at = play(&mut motion, at, 8, 16, (0, 0, 800, 600));
    assert!(!motion.playing(at));
    // A flick of the page: half a second of changes, then still.
    let at = play(&mut motion, at, 60, 20, (0, 100, 1200, 900));
    assert!(!motion.playing(at + Duration::from_millis(600)));
}

#[test]
fn hollow_frames_and_scattered_row_changes_are_not_video() {
    let mut motion = Motion::new(1920, 1080);
    let mut at = Instant::now();
    let step = Duration::from_secs(1) / 30;
    // An L-shaped border (top bar + left sidebar) whose bounding box is the
    // whole screen, and opposite-side changes within the same 32-row band.
    for _ in 0..60 {
        let mut rows = vec![None; 1080];
        rows[..32].fill(Some((0, 1919)));
        for (y, row) in rows.iter_mut().enumerate().take(1080).skip(32) {
            *row = if y % 32 == 0 {
                Some((1888, 1919))
            } else {
                Some((0, 31))
            };
        }
        motion.picture(at, &rows);
        at += step;
    }
    assert!(!motion.playing(at));
}

#[test]
fn playing_ends_when_the_video_stops_or_only_small_noise_remains() {
    let mut motion = Motion::new(1280, 720);
    let start = Instant::now();
    let at = play(&mut motion, start, 30, 55, (64, 64, 320, 192));
    assert!(motion.playing(at));
    // Paused: no more pictures; a short pause keeps it, a long one ends it.
    assert!(motion.playing(at + Duration::from_millis(300)));
    assert!(motion.playing(at + Duration::from_millis(1200)));
    assert!(!motion.playing(at + Duration::from_secs(2)));
    // Played again elsewhere: found again within a second.
    let later = at + Duration::from_secs(3);
    let at = play(&mut motion, later, 30, 55, (640, 320, 320, 192));
    assert!(motion.playing(at));
    // Once only a small cursor/clock keeps ticking elsewhere, it ends after ACTIVE_IDLE.
    let at = play(&mut motion, at, 30, 20, (10, 10, 32, 32));
    assert!(!motion.playing(at));
}

#[test]
fn a_calm_scene_keeps_video_playing() {
    let mut motion = Motion::new(1920, 1080);
    let at = play(&mut motion, Instant::now(), 30, 55, (0, 0, 640, 384));
    assert!(motion.playing(at));
    // Only a part changes, 15 times a second, for three seconds.
    let t = play(&mut motion, at, 15, 45, (128, 128, 256, 128));
    assert!(motion.playing(t));
}

#[test]
fn rectangles_are_cut_around_a_hole() {
    let area = Rect::new(0, 0, 100, 100);
    let parts = without(area, Rect::new(20, 30, 40, 50));
    assert_eq!(
        parts.iter().map(Rect::area).sum::<u64>(),
        100 * 100 - 40 * 50
    );
    assert_eq!(without(area, Rect::new(0, 0, 100, 100)), vec![]);
    assert_eq!(without(area, Rect::new(200, 0, 10, 10)), vec![area]);
    assert_eq!(
        intersection(area, Rect::new(90, 90, 20, 20)),
        Some(Rect::new(90, 90, 10, 10))
    );
}

#[test]
fn a_page_scrolled_by_a_finger_is_no_video() {
    let mut motion = Motion::new(1920, 1080);
    let mut at = Instant::now();
    // A long mail scrolled for two seconds at 60 pictures a second: the
    // whole page changes in each picture, as a video would.
    for _ in 0..120 {
        motion.scrolled(at);
        at = play(&mut motion, at, 60, 1, (300, 100, 1200, 900));
    }
    // The flick goes on for a second after the finger lifts.
    let at = play(&mut motion, at, 60, 60, (300, 100, 1200, 900));
    assert!(!motion.playing(at));
    // A video afterwards is found as ever.
    let at = play(
        &mut motion,
        at + Duration::from_secs(1),
        30,
        30,
        (100, 200, 640, 360),
    );
    assert!(motion.playing(at));
}

#[test]
fn a_window_dragged_is_no_video() {
    let mut motion = Motion::new(1920, 1080);
    let mut at = Instant::now();
    // A window dragged across the screen for two seconds, at 60 pictures
    // a second: the windows say it moves.
    for i in 0..120u32 {
        motion.rearranged(at);
        at = play(&mut motion, at, 60, 1, (100 + i * 8, 200, 640, 400));
    }
    assert!(!motion.playing(at));
    // A video afterwards is found as ever.
    let at = play(
        &mut motion,
        at + Duration::from_secs(1),
        30,
        30,
        (100, 200, 640, 360),
    );
    assert!(motion.playing(at));
}

#[test]
fn the_video_covers_all_of_a_screen_off_the_macroblock_grid() {
    // A phone's screen: 2340 by 1080, neither a multiple of 16.
    assert_eq!(video_cover(2340, 1080), Rect::new(0, 0, 2352, 1088));
    // A tablet's, on the grid already: the same size.
    assert_eq!(video_cover(2560, 1600), Rect::new(0, 0, 2560, 1600));
}
