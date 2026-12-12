// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::pixels::{self, update};
use super::*;

/// Records a packed BGRx picture of `size`.
fn record(latest: &Latest, size: (u32, u32), bytes: &[u8], at: Instant) {
    latest.record_with(size, at, |screen, rows| {
        update(bytes, (size.0 as usize, 0, 0), screen, rows, pixels::bgra)
    });
}

#[test]
fn changes_add_up_until_the_sender_takes_them() {
    let latest = Latest::default();
    let now = Instant::now();
    let mut picture = [1u8; 24];
    // The first picture changes everything, whatever it shows.
    record(&latest, (3, 2), &picture, now);
    let news = latest.take(Duration::ZERO);
    assert_eq!(news.changed, Changed::Everything);
    assert_eq!(news.since, Some(now));
    // The same picture again is no news.
    record(&latest, (3, 2), &picture, now);
    assert_eq!(latest.take(Duration::ZERO).changed, Changed::Nothing);
    // Changes not yet taken add up.
    picture[4] = 2;
    record(&latest, (3, 2), &picture, now);
    picture[20] = 3;
    record(&latest, (3, 2), &picture, now);
    assert_eq!(
        latest.take(Duration::ZERO).changed,
        Changed::Area(Rect::new(1, 0, 2, 2))
    );
    let mut out = Vec::new();
    let read = latest.read(None, &mut out).unwrap();
    assert_eq!(read, (3, 2, Rect::new(0, 0, 3, 2)));
    assert_eq!(out[1], 0x010102);
    // Reading an area copies just that; one that does not fit, everything.
    let read = latest.read(Some(Rect::new(2, 1, 1, 1)), &mut out).unwrap();
    assert_eq!(
        (read.2, out.as_slice()),
        (Rect::new(2, 1, 1, 1), &[0x010103][..])
    );
    let read = latest.read(Some(Rect::new(2, 1, 5, 5)), &mut out).unwrap();
    assert_eq!(read.2, Rect::new(0, 0, 3, 2));
    // A picture of another size changes everything.
    record(&latest, (2, 2), &[0; 16], now);
    assert_eq!(latest.take(Duration::ZERO).changed, Changed::Everything);
}

#[test]
fn a_black_picture_is_mostly_black_and_a_white_one_is_not() {
    let black = vec![0u8; 32 * 18 * 4];
    assert!(pixels::mostly_black(&black, 32, 18, 0));
    let white = vec![0xffu8; 32 * 18 * 4];
    assert!(!pixels::mostly_black(&white, 32, 18, 0));
    // An all-white picture is blank too, of one colour; a picture is not.
    assert_eq!(pixels::blank(&black, 32, 18, 0), pixels::Blank::Black);
    assert_eq!(pixels::blank(&white, 32, 18, 0), pixels::Blank::OneColour);
    let mut desktop = white.clone();
    desktop[..32 * 9 * 4].fill(0x40);
    assert_eq!(pixels::blank(&desktop, 32, 18, 0), pixels::Blank::No);
    assert_eq!(pixels::blank(&white[..100], 32, 18, 0), pixels::Blank::No);
    // Below 16 on each colour channel is dark; 16 is not. A short slice,
    // and one too small to yield 24 samples, is not black.
    let dim = vec![15u8; 32 * 18 * 4];
    assert!(pixels::mostly_black(&dim, 32, 18, 32 * 4));
    let light = vec![16u8; 32 * 18 * 4];
    assert!(!pixels::mostly_black(&light, 32, 18, 0));
    assert!(!pixels::mostly_black(&black[..100], 32, 18, 0));
    assert!(!pixels::mostly_black(&[0u8; 4 * 4 * 4], 4, 4, 0));
    // 32 by 18 is sampled every third pixel (576 / 160). One bright sample
    // of those is still 99 % dark; two are not. Padding between rows is
    // not read as a pixel.
    let mut almost = black.clone();
    almost[0] = 255;
    assert!(pixels::mostly_black(&almost, 32, 18, 0));
    almost[3 * 4] = 255;
    assert!(!pixels::mostly_black(&almost, 32, 18, 0));
    let stride = 32 * 4 + 8;
    let mut padded = vec![0u8; 18 * stride];
    for y in 0..18 {
        padded[y * stride + 32 * 4..y * stride + stride].fill(255);
    }
    assert!(pixels::mostly_black(&padded, 32, 18, stride));
}

#[test]
fn a_screen_says_how_many_receivers_it_shows() {
    let latest = Latest::default();
    assert_eq!(latest.showing(), 0);
    latest.set_showing(2);
    assert_eq!(latest.showing(), 2);
    latest.set_showing(0);
    assert_eq!(latest.showing(), 0);
}

#[test]
fn waking_ends_the_wait_once() {
    let latest = Latest::default();
    latest.wake();
    let started = Instant::now();
    latest.take(Duration::from_secs(5));
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(latest.read(None, &mut Vec::new()).is_none());
}

#[test]
fn a_part_told_as_changed_is_compared_alone() {
    let width = 8;
    let mut screen = vec![0u32; width * 6];
    let mut rows = Vec::new();
    // A 3 by 2 part at (4, 1), with a stride of 4 pixels; one pixel the same.
    let mut part = vec![0u8; 4 * 4 * 2];
    for (i, p) in part.chunks_exact_mut(4).enumerate() {
        p[0] = if i == 1 { 0 } else { 9 };
    }
    let area = Rect::new(4, 1, 3, 2);
    let changed = pixels::update_area(
        &part,
        (area, 16),
        width,
        &mut screen,
        &mut rows,
        pixels::bgra,
    );
    assert_eq!(changed, Some(Some(Rect::new(4, 1, 3, 2))));
    assert_eq!(rows[1], Some((4, 6)));
    assert_eq!(rows[2], Some((4, 6)));
    assert_eq!(rows[0], None);
    assert_eq!(screen[width + 4], 9);
    assert_eq!(screen[width + 5], 0);
    // The same again changes nothing; a part off the screen is refused.
    let again = pixels::update_area(
        &part,
        (area, 16),
        width,
        &mut screen,
        &mut rows,
        pixels::bgra,
    );
    assert_eq!(again, Some(None));
    let off = Rect::new(6, 1, 3, 2);
    assert_eq!(
        pixels::update_area(
            &part,
            (off, 16),
            width,
            &mut screen,
            &mut rows,
            pixels::bgra
        ),
        None
    );
}

#[test]
fn a_window_dragged_holds_video_back_but_one_resized_does_not() {
    let latest = Latest::default();
    let size = (320, 320);
    let picture = |value: u8| vec![value; 320 * 320 * 4];
    let window = |x, y, side| WindowRect {
        id: 7,
        x,
        y,
        width: side,
        height: side,
    };
    record(&latest, size, &picture(1), Instant::now());
    latest.set_windows(vec![window(0, 0, 100)]);
    // Maximized: another place and size, redrawn whole. Video carries it.
    latest.set_windows(vec![window(10, 10, 200)]);
    record(&latest, size, &picture(2), Instant::now());
    assert!(latest.burst());
    // Dragged: its layer is copied, no video.
    latest.set_windows(vec![window(50, 50, 200)]);
    record(&latest, size, &picture(3), Instant::now());
    assert!(!latest.burst());
}

#[test]
fn a_window_whose_copies_save_little_goes_as_video() {
    let latest = Latest::default();
    let size = (320, 320);
    let picture = |value: u8| vec![value; 320 * 320 * 4];
    let window = |x| WindowRect {
        id: 7,
        x,
        y: 0,
        width: 100,
        height: 100,
    };
    record(&latest, size, &picture(1), Instant::now());
    latest.set_windows(vec![window(0)]);
    latest.set_windows(vec![window(10)]);
    record(&latest, size, &picture(2), Instant::now());
    assert!(!latest.burst());
    // Light frames: its copies pay, it stays exact.
    latest.frame_sent(20 << 10, false);
    latest.frame_sent(20 << 10, false);
    record(&latest, size, &picture(3), Instant::now());
    assert!(!latest.burst());
    // Heavy frames in a row: video, and still while it goes on moving.
    latest.frame_sent(600 << 10, false);
    latest.frame_sent(600 << 10, false);
    latest.set_windows(vec![window(20)]);
    record(&latest, size, &picture(4), Instant::now());
    assert!(latest.burst());
}

#[test]
fn a_dragged_window_paced_in_bands_goes_as_video() {
    let latest = Latest::default();
    let size = (320, 320);
    let picture = |value: u8| vec![value; 320 * 320 * 4];
    let window = |x| WindowRect {
        id: 7,
        x,
        y: 0,
        width: 100,
        height: 100,
    };
    record(&latest, size, &picture(1), Instant::now());
    latest.set_windows(vec![window(0)]);
    latest.set_windows(vec![window(10)]);
    record(&latest, size, &picture(2), Instant::now());
    assert!(!latest.burst());
    // Light frames, each within the link's share, but what changed went
    // down the screen in bands: the copies did not pay. Video, at once.
    latest.frame_sent(20 << 10, true);
    latest.frame_sent(20 << 10, true);
    latest.set_windows(vec![window(20)]);
    record(&latest, size, &picture(3), Instant::now());
    assert!(latest.burst());
}

#[test]
fn a_dragged_window_goes_as_video_until_windows_stop_moving() {
    let latest = Latest::default();
    let size = (320, 320);
    let picture = |value: u8| vec![value; 320 * 320 * 4];
    let window = |x| WindowRect {
        id: 7,
        x,
        y: 0,
        width: 100,
        height: 100,
    };
    record(&latest, size, &picture(1), Instant::now());
    latest.set_windows(vec![window(0)]);
    latest.set_windows(vec![window(10)]);
    record(&latest, size, &picture(2), Instant::now());
    latest.frame_sent(20 << 10, true);
    latest.frame_sent(20 << 10, true);
    latest.set_windows(vec![window(20)]);
    record(&latest, size, &picture(3), Instant::now());
    assert!(latest.burst(), "video while it moves");
    // The drag ended: the windows stayed where they were for a while.
    std::thread::sleep(Duration::from_millis(600));
    latest.set_windows(vec![window(20)]);
    // A window that moves next is copied, as any other at first: not video
    // for seconds after the drag that went as video.
    latest.set_windows(vec![window(30)]);
    record(&latest, size, &picture(4), Instant::now());
    assert!(!latest.burst());
}

#[test]
fn a_finger_that_scrolls_keeps_what_moves_exact_but_a_tap_does_not() {
    use vitral_proto::{touch, Message};
    let finger = |phase, x, y| Message::Touch {
        output: 0,
        id: 1,
        phase,
        x,
        y,
        size: 0,
    };
    let latest = Latest::default();
    let size = (320, 320);
    let picture = |value: u8| vec![value; 320 * 320 * 4];
    record(&latest, size, &picture(1), Instant::now());
    // A tap, jittering a few pixels: what it opens goes as video.
    latest.input(&finger(touch::DOWN, 100, 100));
    latest.input(&finger(touch::MOVE, 103, 98));
    record(&latest, size, &picture(2), Instant::now());
    assert!(latest.burst());
    // The finger then scrolls: what moves stays exact, copied as it goes.
    latest.input(&finger(touch::MOVE, 100, 140));
    record(&latest, size, &picture(3), Instant::now());
    assert!(!latest.burst());
}

#[test]
fn a_scroll_paced_in_bands_goes_as_video_until_scrolling_stops() {
    use vitral_proto::{touch, Message};
    let finger = |phase, x, y| Message::Touch {
        output: 0,
        id: 1,
        phase,
        x,
        y,
        size: 0,
    };
    let wheel = Message::PointerAxis {
        horizontal: 0,
        vertical: 120,
    };
    let latest = Latest::default();
    let size = (320, 320);
    let picture = |value: u8| vec![value; 320 * 320 * 4];
    record(&latest, size, &picture(1), Instant::now());

    // A finger scroll starts exact so LayerCopy can carry it losslessly.
    latest.input(&finger(touch::DOWN, 100, 100));
    latest.input(&finger(touch::MOVE, 100, 140));
    record(&latest, size, &picture(2), Instant::now());
    assert!(!latest.burst());

    // Paced frames in bands: copies did not pay, so video takes over rather
    // than sweeping horizontal rolling-shutter bands across a live scroll.
    latest.frame_sent(20 << 10, true);
    latest.frame_sent(20 << 10, true);
    latest.input(&finger(touch::MOVE, 100, 180));
    latest.input(&wheel);
    latest.scrolled();
    record(&latest, size, &picture(3), Instant::now());
    assert!(latest.burst(), "paced scroll must switch to atomic video");

    // Once scrolling pauses past UNPAID_FOR, the next scroll starts exact again.
    std::thread::sleep(Duration::from_millis(600));
    latest.input(&wheel);
    record(&latest, size, &picture(4), Instant::now());
    assert!(!latest.burst());
}

#[test]
fn uncopiable_scroll_releases_video_on_frame_one_without_affecting_window_drags() {
    use vitral_proto::{touch, Message};
    let finger = |phase, x, y| Message::Touch {
        output: 0,
        id: 1,
        phase,
        x,
        y,
        size: 0,
    };
    let latest = Latest::default();
    let size = (320, 320);
    let picture = |value: u8| vec![value; 320 * 320 * 4];
    record(&latest, size, &picture(1), Instant::now());

    // Finger drag triggers scroll suppression initially.
    latest.input(&finger(touch::DOWN, 100, 100));
    latest.input(&finger(touch::MOVE, 100, 140));
    record(&latest, size, &picture(2), Instant::now());
    assert!(!latest.burst());

    // When frame-1 copy_scrolled reports NotCopied, video is released immediately.
    assert!(latest.scroll_not_copied());
    assert!(latest.burst());

    // Active window drags are never overridden by scroll_not_copied.
    std::thread::sleep(Duration::from_millis(550));
    let win = |x| WindowRect {
        id: 9,
        x,
        y: 0,
        width: 120,
        height: 120,
    };
    latest.set_windows(vec![win(0)]);
    latest.set_windows(vec![win(24)]);
    record(&latest, size, &picture(3), Instant::now());
    assert!(!latest.burst());
    assert!(!latest.scroll_not_copied());
    assert!(!latest.burst());
}

#[test]
fn a_video_past_the_screen_repeats_its_edges() {
    let latest = Latest::default();
    let mut out = Vec::new();
    assert!(
        !latest.read_padded(Rect::new(0, 0, 4, 4), &mut out),
        "no picture yet"
    );
    // A 3 by 2 screen, each pixel its own blue.
    let picture: Vec<u8> = (1..=6u8).flat_map(|b| [b, 0, 0, 0]).collect();
    record(&latest, (3, 2), &picture, Instant::now());
    assert!(latest.read_padded(Rect::new(0, 0, 4, 4), &mut out));
    assert_eq!(out, [1, 2, 3, 3, 4, 5, 6, 6, 4, 5, 6, 6, 4, 5, 6, 6]);
    // Inside the screen, what is there; past its start, nothing.
    assert!(latest.read_padded(Rect::new(1, 1, 2, 1), &mut out));
    assert_eq!(out, [5, 6]);
    assert!(!latest.read_padded(Rect::new(3, 0, 2, 2), &mut out));
}

#[test]
fn a_stacked_list_says_so_with_the_windows() {
    let latest = Latest::default();
    let window = |id| WindowRect {
        id,
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    assert!(!latest.windows().stacked);
    latest.set_stacked_windows(vec![window(2), window(1)]);
    let seen = latest.windows();
    assert!(seen.stacked);
    assert_eq!(seen.now, [window(2), window(1)]);
    latest.set_windows(vec![window(1)]);
    let seen = latest.windows();
    assert!(!seen.stacked);
    assert_eq!(seen.before, [window(2), window(1)]);
}
