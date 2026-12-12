// SPDX-License-Identifier: AGPL-3.0-only

use std::time::{Duration, Instant};

use vitral_proto::Message;

use super::*;

fn axis(horizontal: i32, vertical: i32) -> Message {
    Message::PointerAxis {
        horizontal,
        vertical,
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Plays `messages`, one every 16 ms from `t0`, then waits until `end`
/// the way the input thread does, and returns every call in order.
fn calls(scroll: &mut Scroll, t0: Instant, messages: &[Message], end: Instant) -> Vec<Axis> {
    let mut out = Vec::new();
    let mut now = t0;
    for msg in messages {
        out.extend(scroll.expire(now));
        out.extend(scroll.plan(msg, now));
        now += ms(16);
    }
    while let Some(at) = scroll.due().filter(|&at| at <= end) {
        out.extend(scroll.expire(at));
    }
    out
}

#[test]
fn smooth_steps_then_a_gap_get_exactly_one_finish() {
    let mut scroll = Scroll::default();
    let t0 = Instant::now();
    let out = calls(
        &mut scroll,
        t0,
        &[axis(0, 30), axis(0, 30), axis(0, -60)],
        t0 + ms(1000),
    );
    assert_eq!(
        out,
        [
            Axis::Smooth { dx: 0.0, dy: 3.75 },
            Axis::Smooth { dx: 0.0, dy: 3.75 },
            Axis::Smooth { dx: 0.0, dy: -7.5 },
            Axis::Finish,
        ]
    );
    assert_eq!(scroll.due(), None);
}

#[test]
fn the_finish_waits_for_the_gap_after_the_last_step() {
    let mut scroll = Scroll::default();
    let t0 = Instant::now();
    scroll.plan(&axis(0, 30), t0);
    scroll.plan(&axis(0, 30), t0 + ms(100));
    // 100 ms of steps that keep coming: not finished yet.
    assert_eq!(scroll.expire(t0 + ms(100) + GAP - ms(1)), None);
    assert_eq!(scroll.due(), Some(t0 + ms(100) + GAP));
    assert_eq!(scroll.expire(t0 + ms(100) + GAP), Some(Axis::Finish));
    assert_eq!(scroll.expire(t0 + ms(1000)), None);
}

#[test]
fn smooth_steps_then_a_button_finish_before_the_button() {
    let mut scroll = Scroll::default();
    let t0 = Instant::now();
    scroll.plan(&axis(30, 0), t0);
    let button = Message::PointerButton {
        button: 0x110,
        pressed: true,
    };
    assert_eq!(scroll.plan(&button, t0 + ms(10)), [Axis::Finish]);
    // Finished once: no finish after the gap, none before the release.
    assert_eq!(scroll.due(), None);
    assert!(scroll.plan(&button, t0 + ms(20)).is_empty());
}

#[test]
fn a_key_a_finger_or_a_wheel_step_finish_the_smooth_scroll_first() {
    let t0 = Instant::now();
    let key = Message::Key {
        key: 30,
        pressed: true,
    };
    let finger = Message::Touch {
        output: 0,
        id: 1,
        phase: vitral_proto::touch::DOWN,
        x: 0,
        y: 0,
        size: 0,
    };
    for msg in [key, finger] {
        let mut scroll = Scroll::default();
        scroll.plan(&axis(0, 30), t0);
        assert_eq!(scroll.plan(&msg, t0), [Axis::Finish]);
    }
    let mut scroll = Scroll::default();
    scroll.plan(&axis(0, 30), t0);
    assert_eq!(
        scroll.plan(&axis(0, 120), t0),
        [Axis::Finish, Axis::Discrete { axis: 0, steps: 1 }]
    );
}

#[test]
fn wheel_steps_alone_get_no_finish() {
    let mut scroll = Scroll::default();
    let t0 = Instant::now();
    let out = calls(
        &mut scroll,
        t0,
        &[axis(0, 120), axis(-240, 0), axis(120, -120)],
        t0 + ms(1000),
    );
    assert_eq!(
        out,
        [
            Axis::Discrete { axis: 0, steps: 1 },
            Axis::Discrete { axis: 1, steps: -2 },
            Axis::Discrete { axis: 0, steps: -1 },
            Axis::Discrete { axis: 1, steps: 1 },
        ]
    );
    assert_eq!(scroll.due(), None);
}

#[test]
fn pointer_motion_and_no_input_leave_the_smooth_scroll_going_on() {
    let mut scroll = Scroll::default();
    let t0 = Instant::now();
    assert_eq!(scroll.interrupt(), None);
    scroll.plan(&axis(0, 30), t0);
    let motion = Message::PointerMotion {
        output: 0,
        x: 1,
        y: 1,
    };
    assert!(scroll.plan(&motion, t0).is_empty());
    assert_eq!(scroll.interrupt(), Some(Axis::Finish));
}
