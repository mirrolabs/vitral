// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::*;

/// A watch over a 128 by 64 screen and its mirror, both black.
fn watch() -> Watch {
    Watch {
        screen: vec![0; 128 * 64],
        mirror: vec![0; 128 * 64],
        ..Default::default()
    }
}

#[test]
fn a_cell_behind_for_long_is_said_then_its_catching_up() {
    let mut w = watch();
    let t = Instant::now();
    let size = (128, 64);
    // The screen changes at its top left corner; the device lags.
    w.screen[0] = 0x00ff_ffff;
    assert_eq!(look(&mut w, size, &[], t), Found::default());
    let found = look(&mut w, size, &[], t + LATE);
    assert_eq!(found.late, Some((Rect::new(0, 0, 64, 64), LATE)));
    // Said once.
    assert_eq!(look(&mut w, size, &[], t + 2 * LATE), Found::default());
    w.mirror[0] = 0x00ff_ffff;
    let found = look(&mut w, size, &[], t + 3 * LATE);
    assert_eq!(found.caught, Some((Rect::new(0, 0, 64, 64), 3 * LATE)));
}

#[test]
fn where_the_video_shows_the_exact_pixels_may_wait() {
    let mut w = watch();
    let t = Instant::now();
    let video = [Rect::new(0, 0, 64, 64)];
    w.screen[0] = 0x00ff_ffff;
    assert_eq!(look(&mut w, (128, 64), &video, t), Found::default());
    assert_eq!(look(&mut w, (128, 64), &video, t + LATE), Found::default());
    // Still below the video for long, since the second look: said once.
    let found = look(&mut w, (128, 64), &video, t + LATE + LINGERS);
    assert_eq!(found.lingering, Some(Rect::new(0, 0, 64, 64)));
    assert_eq!(
        look(&mut w, (128, 64), &video, t + 2 * LINGERS),
        Found::default()
    );
}

#[test]
fn what_lags_now_is_counted_however_short() {
    let mut w = watch();
    let t = Instant::now();
    w.screen[100] = 1;
    look(&mut w, (128, 64), &[], t);
    let (count, area, oldest) = behind_now(&w, t + EVERY);
    assert_eq!(
        (count, area, oldest),
        (1, Some(Rect::new(64, 0, 64, 64)), EVERY)
    );
}

#[test]
fn where_the_video_shows_is_said_short() {
    assert_eq!(shown(&[]), "none");
    let video = [Rect::new(0, 0, 32, 32), Rect::new(64, 32, 32, 32)];
    assert_eq!(shown(&video), "2 areas, 2048 pixels, within 0,0 (96x64)");
}

#[test]
fn what_stays_behind_goes_again_with_what_waits() {
    let now = Instant::now();
    let (mut unsent, mut since) = (Changed::Nothing, None);
    assert!(send_again(
        &mut unsent,
        &mut since,
        Rect::new(0, 128, 256, 64),
        now
    ));
    assert_eq!(unsent, Changed::Area(Rect::new(0, 128, 256, 64)));
    assert_eq!(since, Some(now));
    let mut unsent = Changed::Area(Rect::new(0, 0, 64, 64));
    assert!(send_again(
        &mut unsent,
        &mut since,
        Rect::new(0, 128, 64, 64),
        now
    ));
    assert_eq!(unsent, Changed::Area(Rect::new(0, 0, 64, 192)));
    // What waits already, behind the pace of a large change, is not
    // queued again: nothing more goes.
    let mut unsent = Changed::Area(Rect::new(0, 0, 2560, 1267));
    assert!(!send_again(
        &mut unsent,
        &mut since,
        Rect::new(0, 0, 2560, 1088),
        now
    ));
    assert_eq!(unsent, Changed::Area(Rect::new(0, 0, 2560, 1267)));
    let mut unsent = Changed::Everything;
    assert!(!send_again(
        &mut unsent,
        &mut since,
        Rect::new(0, 0, 64, 64),
        now
    ));
}

#[test]
fn a_short_lag_is_not_said() {
    let mut w = watch();
    let t = Instant::now();
    w.screen[64] = 1;
    look(&mut w, (128, 64), &[], t);
    w.mirror[64] = 1;
    assert_eq!(look(&mut w, (128, 64), &[], t + EVERY), Found::default());
}

#[test]
fn video_cell_grid_marks_exact_overlapped_cells_including_partial_edges() {
    let mut mask = Vec::new();
    // 192x128 -> 3x2 grid of 64x64 cells.
    let video = [Rect::new(32, 0, 64, 32), Rect::new(128, 64, 64, 64)];
    mark_video_cells(&mut mask, (192, 128), &video);
    // Row 0: cells (0,0) and (1,0) covered, (2,0) clear.
    // Row 1: cells (0,1) and (1,1) clear, (2,1) covered.
    assert_eq!(mask, [true, true, false, false, false, true]);
}

#[test]
fn a_cell_behind_is_looked_at_often_only_where_that_costs_little() {
    let (phone, tablet) = ((2340, 1080), (2560, 1600));
    // No video shows: a phone's cells behind are looked at every [`EVERY`].
    assert_eq!(watch_interval((1920, 1080), true, None), EVERY);
    assert_eq!(watch_interval(phone, true, None), EVERY);
    assert_eq!(watch_interval((1920, 1080), false, None), EVERY_LARGE);
    assert_eq!(watch_interval(phone, false, None), EVERY_LARGE);
    assert_eq!(watch_interval(tablet, true, None), EVERY_LARGE);
    assert_eq!(watch_interval(tablet, false, None), EVERY_LARGE);
    assert_eq!(watch_interval((3840, 2160), true, None), EVERY_LARGE);
    // While the video shows, in some cells or in all, a phone's screen
    // is looked at no more often than a larger one, a cell behind or not.
    for all in [false, true] {
        assert_eq!(watch_interval(phone, true, Some(all)), EVERY_LARGE);
        assert_eq!(watch_interval(tablet, true, Some(all)), EVERY_LARGE);
    }
    assert_eq!(watch_interval(phone, false, Some(false)), EVERY_LARGE);
    assert_eq!(watch_interval(phone, false, Some(true)), EVERY_VIDEO);
    assert_eq!(watch_interval(tablet, false, Some(true)), EVERY_VIDEO);
    // A screen of 1920 by 1080 keeps its looks while the video shows.
    assert_eq!(watch_interval((1920, 1080), true, Some(false)), EVERY);
}

#[test]
fn full_video_cover_does_not_read_mirror_buffer() {
    let mut w = Watch {
        screen: vec![0x0012_3456; 128 * 64],
        // Intentionally empty mirror: must not be indexed when video covers all cells.
        mirror: Vec::new(),
        ..Default::default()
    };
    let t = Instant::now();
    let full = [Rect::new(0, 0, 128, 64)];
    assert_eq!(look(&mut w, (128, 64), &full, t), Found::default());
    assert_eq!(look(&mut w, (128, 64), &full, t + LATE), Found::default());
    assert_eq!(
        look(&mut w, (128, 64), &full, t + LATE + LINGERS).lingering,
        Some(Rect::new(0, 0, 128, 64))
    );
}
