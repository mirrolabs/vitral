// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use std::time::{Duration, Instant};

use vitral_proto::{touch, Message, Rect};

use crate::screen::moves::WindowRect;
use crate::screen::Latest;

const SIZE: (u32, u32) = (640, 480);

fn finger(phase: u8, x: i32, y: i32) -> Message {
    Message::Touch {
        output: 0,
        id: 1,
        phase,
        x,
        y,
        size: 0,
    }
}

/// Records a picture that changed `area` (all of the screen for the first).
fn record(latest: &Latest, area: Rect, value: u32, at: Instant) {
    latest.record_with(SIZE, at, |screen, rows| {
        rows.clear();
        rows.resize(SIZE.1 as usize, None);
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                screen[(y * SIZE.0 + x) as usize] = value;
            }
            rows[y as usize] = Some((area.x, area.x + area.w - 1));
        }
        Some(Some(area))
    });
}

/// A screen with its first picture, and a finger that touched at
/// (100, 100) and moved to `to`.
fn dragged(to: (i32, i32)) -> (Latest, Instant) {
    let latest = Latest::default();
    let start = Instant::now();
    record(&latest, Rect::new(0, 0, SIZE.0, SIZE.1), 1, start);
    latest.input_at(&finger(touch::DOWN, 100, 100), start);
    latest.input_at(&finger(touch::MOVE, to.0, to.1), start);
    (latest, start)
}

/// A selection's edge, a 400th of the screen or so: 32 by 24 pixels.
const EDGE: u64 = 32 * 24;

#[test]
fn a_drag_whose_frames_copy_nothing_goes_as_video_until_the_finger_lifts() {
    let (latest, start) = dragged((100, 140));
    let at = start + Duration::from_millis(16);
    // A small change, held back as a scroll's.
    record(&latest, Rect::new(100, 100, 32, 40), 2, at);
    assert!(!latest.burst_at(at));
    // A first frame that copies nothing tells nothing yet: what the touch
    // lit may be what changed.
    latest.drag_frame_at(false, EDGE, at);
    assert!(!latest.dragging());
    assert!(!latest.burst_at(at));
    // A second: the drag is no scroll. Video at once, from a small change.
    latest.drag_frame_at(false, EDGE, at);
    assert!(latest.dragging());
    assert!(latest.burst_at(at));
    // Moving on keeps it so, past a tap's time, and frames that copy then
    // change nothing.
    let later = at + Duration::from_secs(1);
    latest.input_at(&finger(touch::MOVE, 200, 300), later);
    latest.drag_frame_at(true, EDGE, later);
    record(&latest, Rect::new(100, 100, 32, 40), 3, later);
    assert!(latest.dragging() && latest.burst_at(later));
    // Lifted: the next finger that moves is held back as a scroll again.
    latest.input_at(&finger(touch::UP, 200, 300), later);
    assert!(!latest.dragging());
    let next = later + Duration::from_secs(1);
    latest.input_at(&finger(touch::DOWN, 100, 100), next);
    latest.input_at(&finger(touch::MOVE, 100, 140), next);
    record(&latest, Rect::new(100, 100, 32, 40), 4, next);
    assert!(!latest.dragging() && !latest.burst_at(next));
}

#[test]
fn a_scroll_copied_in_its_first_frame_stays_exact() {
    let (latest, start) = dragged((100, 160));
    let at = start + Duration::from_millis(16);
    latest.drag_frame_at(true, 600 * 400, at);
    // Frames that then copy nothing do not make it a drawing.
    latest.drag_frame_at(false, 600 * 400, at);
    latest.drag_frame_at(false, 600 * 400, at);
    latest.input_at(&finger(touch::MOVE, 100, 220), at);
    record(&latest, Rect::new(0, 0, 600, 400), 2, at);
    assert!(!latest.dragging());
    assert!(!latest.burst_at(at));
}

#[test]
fn frames_that_change_little_or_come_before_a_move_tell_nothing() {
    let latest = Latest::default();
    let start = Instant::now();
    record(&latest, Rect::new(0, 0, SIZE.0, SIZE.1), 1, start);
    // No finger moves: frames tell nothing.
    latest.drag_frame_at(false, EDGE, start);
    latest.drag_frame_at(false, EDGE, start);
    assert!(!latest.dragging());
    // A tap's jitter is no move either.
    latest.input_at(&finger(touch::DOWN, 100, 100), start);
    latest.input_at(&finger(touch::MOVE, 103, 98), start);
    latest.drag_frame_at(false, EDGE, start);
    latest.drag_frame_at(false, EDGE, start);
    assert!(!latest.dragging());
    // A caret blinking while the finger moves.
    latest.input_at(&finger(touch::MOVE, 100, 140), start);
    for _ in 0..5 {
        latest.drag_frame_at(false, 2 * 20, start);
    }
    assert!(!latest.dragging());
}

#[test]
fn a_finger_that_sets_off_diagonally_is_told_apart_in_one_frame() {
    let (latest, start) = dragged((120, 118));
    latest.drag_frame_at(false, EDGE, start + Duration::from_millis(16));
    assert!(latest.dragging());
}

#[test]
fn a_window_dragged_by_a_finger_is_left_to_its_copies() {
    let (latest, _) = dragged((140, 100));
    let window = |x| WindowRect {
        id: 3,
        x,
        y: 0,
        width: 200,
        height: 200,
    };
    latest.set_windows(vec![window(0)]);
    latest.set_windows(vec![window(40)]);
    let at = Instant::now();
    latest.drag_frame_at(false, EDGE, at);
    latest.drag_frame_at(false, EDGE, at);
    assert!(!latest.dragging());
    record(&latest, Rect::new(0, 0, 300, 200), 2, at);
    assert!(!latest.burst_at(at));
}

#[test]
fn without_video_nothing_is_chosen_to_go_as_video() {
    for video in [true, false] {
        let (latest, start) = dragged((100, 140));
        latest.set_video(video);
        // A drag that is no scroll.
        let at = start + Duration::from_millis(16);
        latest.drag_frame_at(false, EDGE, at);
        latest.drag_frame_at(false, EDGE, at);
        assert_eq!(latest.dragging(), video);
        // A scroll whose copies do not pay.
        latest.scrolled_at(Instant::now());
        assert_eq!(latest.scroll_not_copied(), video);
    }
}
