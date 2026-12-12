// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::*;
use pw::spa::param::video::VideoFormat;
use vitral_proto::Rect;

fn info(format: VideoFormat, width: u32, height: u32) -> VideoInfoRaw {
    let mut info = VideoInfoRaw::new();
    info.set_format(format);
    info.set_size(spa::utils::Rectangle { width, height });
    info
}

#[test]
fn frames_are_read_with_their_offset_and_stride() {
    // Two rows of two BGRx pixels, after 4 bytes of offset, with 4 bytes
    // of padding at the end of each row.
    let bytes = [
        9, 9, 9, 9, // offset
        1, 2, 3, 0, 4, 5, 6, 0, 0, 0, 0, 0, // row 0 and padding
        7, 8, 9, 0, 10, 11, 12, 0, 0, 0, 0, 0, // row 1 and padding
    ];
    let mut screen = [0; 4];
    let changed = convert(
        &info(VideoFormat::BGRx, 2, 2),
        &bytes,
        (4, 12),
        &mut screen,
        &mut Vec::new(),
    );
    assert_eq!(changed, Some(Some(Rect::new(0, 0, 2, 2))));
    assert_eq!(screen, [0x030201, 0x060504, 0x090807, 0x0c0b0a]);
    // The same picture again changes nothing; the unused byte is ignored.
    let mut again = bytes;
    again[7] = 0xff;
    let changed = convert(
        &info(VideoFormat::BGRx, 2, 2),
        &again,
        (4, 12),
        &mut screen,
        &mut Vec::new(),
    );
    assert_eq!(changed, Some(None));
}

#[test]
fn rgb_orders_are_swapped_and_short_buffers_refused() {
    let mut screen = [0; 1];
    convert(
        &info(VideoFormat::RGBx, 1, 1),
        &[1, 2, 3, 0],
        (0, 0),
        &mut screen,
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(screen, [0x010203]);
    let mut screen = [7; 4];
    let short = convert(
        &info(VideoFormat::BGRx, 2, 2),
        &[0; 12],
        (0, 0),
        &mut screen,
        &mut Vec::new(),
    );
    assert!(short.is_none());
    assert_eq!(screen, [7; 4], "nothing is written from a short buffer");
    let unknown = convert(
        &info(VideoFormat::I420, 1, 1),
        &[0; 4],
        (0, 0),
        &mut [0; 1],
        &mut Vec::new(),
    );
    assert!(unknown.is_none());
    // A screen that is not whole rows of the picture.
    let odd = convert(
        &info(VideoFormat::BGRx, 2, 2),
        &[0; 16],
        (0, 0),
        &mut [0; 3],
        &mut Vec::new(),
    );
    assert!(odd.is_none());
}

#[test]
fn the_changed_area_is_the_smallest_around_what_differs() {
    // Four rows of five pixels; pixels (1, 1) and (3, 2) change.
    let info = info(VideoFormat::BGRx, 5, 4);
    let mut bytes = [0u8; 80];
    let mut screen = [0u32; 20];
    assert_eq!(
        convert(&info, &bytes, (0, 0), &mut screen, &mut Vec::new()),
        Some(None)
    );
    bytes[(5 + 1) * 4] = 0xaa;
    bytes[(10 + 3) * 4 + 2] = 0xbb;
    let changed = convert(&info, &bytes, (0, 0), &mut screen, &mut Vec::new());
    assert_eq!(changed, Some(Some(Rect::new(1, 1, 3, 2))));
    assert_eq!((screen[6], screen[13]), (0xaa, 0xbb_0000));
    assert_eq!(screen.iter().filter(|&&p| p != 0).count(), 2);
}

#[test]
fn window_poll_throttles_during_video_and_wakes_on_window_drag() {
    let mut poll = WindowPoll::default();
    let t0 = Instant::now();
    let w1 = WindowRect {
        id: 7,
        x: 100,
        y: 50,
        width: 800,
        height: 600,
    };
    // First frame always polls even while video is showing.
    assert!(poll.should_poll(t0, true));
    poll.observed(t0, &[w1]);
    // Steady video playback skips D-Bus calls within VIDEO_WINDOW_POLL.
    assert!(!poll.should_poll(t0 + Duration::from_millis(16), true));
    assert!(!poll.should_poll(t0 + Duration::from_millis(200), true));
    // Non-video desktop always polls every frame.
    assert!(poll.should_poll(t0 + Duration::from_millis(16), false));
    // After VIDEO_WINDOW_POLL, video polls once and detects a window drag.
    let t1 = t0 + VIDEO_WINDOW_POLL;
    assert!(poll.should_poll(t1, true));
    let moved = WindowRect { x: 140, ..w1 };
    poll.observed(t1, &[moved]);
    // Active drag keeps per-frame polling until MOVE_COOLDOWN elapses.
    assert!(poll.should_poll(t1 + Duration::from_millis(16), true));
    let t2 = t1 + MOVE_COOLDOWN;
    poll.observed(t2, &[moved]);
    assert!(!poll.should_poll(t2 + Duration::from_millis(16), true));
}

#[test]
fn a_cursor_only_buffer_does_not_replace_a_picture_when_drained() {
    // Kept picture, newer cursor-only buffer: the picture stays.
    assert!(!keeps_newer(true, false));
    // A newer picture always replaces the one kept.
    assert!(keeps_newer(true, true));
    assert!(keeps_newer(false, true));
    // Without a picture, the newest buffer is kept.
    assert!(keeps_newer(false, false));
    // Picture, then cursor-only, then cursor-only: the picture is kept.
    let kept =
        [true, false, false]
            .into_iter()
            .enumerate()
            .reduce(|kept, newer| match keeps_newer(kept.1, newer.1) {
                true => newer,
                false => kept,
            });
    assert_eq!(kept, Some((0, true)));
}
