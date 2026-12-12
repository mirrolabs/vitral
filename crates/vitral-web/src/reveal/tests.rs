// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::*;

fn update(rect: Rect) -> Message {
    Message::LayerUpdate {
        layer: 1,
        rect,
        encoding: vitral_proto::Encoding::Raw,
        data: Vec::new(),
    }
}

#[test]
fn small_single_frame_reveals_immediately_once_drawn() {
    let mut r = Reveal::default();
    r.configure(640, 360);
    r.note_message(&update(Rect::new(0, 0, 640, 360)));
    // Not ready before draw() flushes pixels to the page.
    let _ = r.arm(100.0);
    assert!(!r.take_ready(100.0));
    assert_eq!(r.flush_drawn(100.0), None);
    assert!(r.take_ready(100.0));
    assert!(!r.take_ready(101.0));
}

#[test]
fn paced_bands_hold_reveal_until_last_band_covers_screen() {
    let mut r = Reveal::default();
    r.configure(2340, 1080);
    r.note_message(&update(Rect::new(0, 0, 2340, 200)));
    r.flush_drawn(1000.0);
    let (hard, quiet) = r.arm(1000.0);
    let hard = hard.expect("must arm safety timer");
    let first_quiet = quiet.expect("must arm quiet settle timer");
    assert!(!r.take_ready(1010.0));
    let mut latest_quiet = first_quiet;
    for band in 1..5 {
        let now = 1000.0 + f64::from(band) * 40.0;
        r.note_message(&update(Rect::new(0, band * 200, 2340, 200)));
        latest_quiet = r
            .flush_drawn(now)
            .expect("each partial band refreshes quiet timer");
        assert!(!r.take_ready(now));
    }
    assert!(!r.quiet_ready(first_quiet));
    r.note_message(&update(Rect::new(0, 1000, 2340, 80)));
    assert_eq!(r.flush_drawn(1200.0), None);
    assert!(r.take_ready(1200.0));
    assert!(!r.quiet_ready(latest_quiet));
    assert!(!r.force_ready(hard));
}

#[test]
fn blank_initial_commit_waits_for_real_desktop_before_unveiling() {
    let mut r = Reveal::default();
    r.configure(2340, 1080);
    // Empty 1 KB black commit: draw() runs with zero pending pixel updates.
    assert_eq!(r.flush_drawn(500.0), None);
    let (hard, quiet) = r.arm(500.0);
    let hard = hard.expect("must arm hard timer");
    assert_eq!(quiet, None, "no quiet timer before real pixels arrive");
    assert!(!r.take_ready(1500.0));
    // Real desktop + taskbar arrive 1.2 s later and flush to page.
    r.note_message(&update(Rect::new(0, 0, 2340, 1080)));
    assert_eq!(r.flush_drawn(1700.0), None);
    assert!(r.take_ready(1700.0));
    assert!(!r.force_ready(hard));
}

#[test]
fn dark_desktop_with_taskbar_unveils_after_quiet_settle() {
    let mut r = Reveal::default();
    r.configure(2340, 1080);
    r.note_message(&update(Rect::new(0, 1032, 2340, 48)));
    r.flush_drawn(1000.0);
    let (_hard, quiet) = r.arm(1000.0);
    let q = quiet.expect("must arm quiet settle timer");
    assert!(!r.take_ready(1100.0));
    assert!(r.quiet_ready(q));
    assert!(!r.quiet_ready(q));
}

#[test]
fn safety_timeout_reveals_all_black_screen() {
    let mut r = Reveal::default();
    r.configure(2340, 1080);
    let (hard, _quiet) = r.arm(500.0);
    let hard = hard.expect("must arm");
    assert!(!r.take_ready(2000.0));
    assert!(r.force_ready(hard));
    assert!(!r.force_ready(hard));
}

#[test]
fn reset_invalidates_older_generation_timers() {
    let mut r = Reveal::default();
    r.configure(2340, 1080);
    r.note_message(&update(Rect::new(0, 0, 2340, 200)));
    r.flush_drawn(100.0);
    let (old_hard, old_quiet) = r.arm(100.0);
    let old_hard = old_hard.expect("must arm");
    let old_quiet = old_quiet.expect("must arm quiet");
    r.reset();
    r.configure(2340, 1080);
    let _ = r.arm(200.0);
    assert!(!r.force_ready(old_hard));
    assert!(!r.quiet_ready(old_quiet));
}

#[test]
fn a_blank_white_picture_keeps_the_overlay_until_the_desktop_is_drawn() {
    let mut r = Reveal::default();
    r.configure(2560, 1600);
    let whole = Rect::new(0, 0, 2560, 1600);
    // A display just made: its first picture is all white.
    r.note_message(&update(whole));
    r.note_pixels(&vec![0x00ff_ffff; 2560 * 64]);
    assert_eq!(r.flush_drawn(1000.0), None);
    let (hard, quiet) = r.arm(1000.0);
    let hard = hard.expect("the hard timer is armed for a blank picture");
    assert!(!quiet.is_some_and(|q| r.quiet_ready(q)));
    assert!(!r.take_ready(1000.0), "a white screen is not unveiled");
    assert!(!r.take_ready(2000.0));
    // The desktop comes: text on a wallpaper.
    r.note_message(&update(whole));
    let desktop: Vec<u32> = (0..2560 * 64).map(|i| (i % 251) * 0x0001_0203).collect();
    r.note_pixels(&desktop);
    r.flush_drawn(2400.0);
    assert!(r.take_ready(2400.0));
    assert!(!r.force_ready(hard));
}

#[test]
fn a_screen_that_stays_blank_is_unveiled_at_the_longest_wait() {
    let mut r = Reveal::default();
    r.configure(640, 360);
    r.note_message(&update(Rect::new(0, 0, 640, 360)));
    // Nearly one colour, as a dithered flat picture.
    r.note_pixels(&[0x0010_1010, 0x0012_1110, 0x0010_0f12]);
    r.flush_drawn(100.0);
    let (hard, _) = r.arm(100.0);
    assert!(!r.take_ready(100.0 + MAX_WAIT_MS - 1.0));
    assert!(r.force_ready(hard.expect("armed")));
    // A video's picture is a picture, whatever it shows.
    let mut r = Reveal::default();
    r.configure(640, 360);
    r.note_pixels(&[0; 16]);
    let _ = r.arm(100.0);
    r.mark_rect(Rect::new(0, 0, 640, 360), 100.0);
    assert!(r.take_ready(100.0));
}
