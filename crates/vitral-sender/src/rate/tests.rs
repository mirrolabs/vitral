// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

const FPS: u32 = 60;

/// Acknowledges a frame of `bytes` sent `trip_ms` before `at`.
fn ack(rate: &mut Rate, at: Instant, trip_ms: u64, bytes: usize) {
    let sent = Sent {
        bytes,
        limited: false,
    };
    rate.acked(at, trip_ms * 1000, sent, FPS, 0);
}

/// The same of a frame after which nothing waited to go.
fn ack_limited(rate: &mut Rate, at: Instant, trip_ms: u64, bytes: usize) {
    let sent = Sent {
        bytes,
        limited: true,
    };
    rate.acked(at, trip_ms * 1000, sent, FPS, 0);
}

#[test]
fn an_empty_link_is_filled_fast_once_frames_test_it() {
    let start = Instant::now();
    let mut rate = Rate::default();
    let mut at = start;
    // Full frames that queue nothing: the rate rises, a round trip apart.
    for _ in 0..10 {
        at += Duration::from_millis(20);
        let full = rate.frame_budget(FPS);
        ack(&mut rate, at, 10, full);
    }
    assert!(
        rate.bytes_per_second() > START * 8.0,
        "{}",
        rate.bytes_per_second()
    );
    // Frames after which nothing waited to go say nothing of the link's
    // room: they do not raise the rate, however small they are.
    let before = rate.bytes_per_second();
    for _ in 0..10 {
        at += Duration::from_millis(20);
        ack_limited(&mut rate, at, 10, 100);
    }
    assert_eq!(rate.bytes_per_second(), before);
    // But one that queued lowers it, limited or not.
    at += Duration::from_millis(20);
    ack_limited(&mut rate, at, 60, 100);
    assert!(rate.frame_budget(FPS) < rate.bytes_per_second() as usize / FPS as usize);
}

#[test]
fn a_frame_that_queued_takes_from_the_next() {
    let start = Instant::now();
    let mut rate = Rate::default();
    ack(&mut rate, start, 10, 1000);
    let budget = rate.frame_budget(FPS);
    // 30 ms beyond the shortest round trip, at 60 frames a second: queued.
    ack(&mut rate, start + Duration::from_millis(50), 40, 1000);
    assert_eq!(rate.frame_budget(FPS), (budget as f64 * 0.85) as usize);
    // The next frame, on time, gives the budget back.
    ack(&mut rate, start + Duration::from_millis(70), 10, 1000);
    assert!(rate.frame_budget(FPS) >= budget);
}

#[test]
fn a_queue_drains_under_what_arrives() {
    let start = Instant::now();
    let mut rate = Rate::default();
    ack_limited(&mut rate, start, 10, 1000);
    let mut at = start;
    for _ in 0..3 {
        at += Duration::from_millis(30);
        rate.acked(
            at,
            60_000,
            Sent {
                bytes: 50_000,
                limited: false,
            },
            FPS,
            400_000,
        );
    }
    // Under the start: 0.85 of it, less 400 kB in 200 ms.
    let expected = (UNDER * START - 2_000_000.0).max(LEAST);
    assert_eq!(rate.bytes_per_second(), expected);
    // Frames go on queueing: the rate goes under what arrived since.
    at += Duration::from_millis(100);
    rate.acked(
        at,
        60_000,
        Sent {
            bytes: 50_000,
            limited: false,
        },
        FPS,
        0,
    );
    assert!(rate.bytes_per_second() <= UNDER * 150_000.0 / 0.1);
    // A frame on time: the queue is gone, and the rate is what arrived
    // since it began to drain: the two frames after the third.
    at += Duration::from_millis(100);
    ack(&mut rate, at, 10, 50_000);
    let arrived = 100_000.0 / 0.2;
    assert!(
        (rate.bytes_per_second() - arrived).abs() < 1.0,
        "{}",
        rate.bytes_per_second()
    );
}

#[test]
fn losses_alone_do_not_lower_the_rate() {
    // No loss is ever reported to the rate: only round trips are. A Wi-Fi
    // that loses packets at random but queues nothing keeps its rate.
    let start = Instant::now();
    let mut rate = Rate::default();
    let mut at = start;
    for _ in 0..20 {
        at += Duration::from_millis(20);
        let full = rate.frame_budget(FPS);
        ack(&mut rate, at, 12, full);
    }
    assert!(rate.bytes_per_second() >= START);
}

#[test]
fn the_shortest_round_trip_is_of_the_last_ten_seconds() {
    let start = Instant::now();
    let mut rate = Rate::default();
    ack(&mut rate, start, 5, 1000);
    // Eleven seconds later the path is longer: 40 ms is its new shortest,
    // not a queue over the 5 ms of before.
    let later = start + Duration::from_secs(11);
    ack(&mut rate, later, 40, 1000);
    let budget = rate.frame_budget(FPS);
    ack(&mut rate, later + Duration::from_millis(20), 40, 1000);
    assert!(rate.frame_budget(FPS) >= budget);
}

#[test]
fn a_whole_frame_takes_its_own_time_and_the_rate_finds_the_link() {
    // Whole frames of 1.2 MB, one at a time, over a link of 10 Mbit/s and
    // a 6 ms round trip: each waits for the one before, and is sent in
    // what the link takes for it.
    let link = 10e6 / 8.0;
    let bytes = 1_200_000;
    let start = Instant::now();
    let mut rate = Rate::default();
    ack(&mut rate, start, 6, 1000);
    let mut at = start;
    for _ in 0..40 {
        let trip = 6 + (bytes as f64 / link * 1000.0) as u64;
        at += Duration::from_millis(trip);
        ack(&mut rate, at, trip, bytes);
    }
    // Neither held at the start's 30 Mbit/s nor fallen to the least: within
    // a tenth of the link.
    let found = rate.bytes_per_second();
    assert!((found - link).abs() < link / 10.0, "{found}");
    // A whole frame that took what the rate says is no queue: the next
    // frame's budget stays.
    let budget = rate.frame_budget(FPS);
    let trip = 6 + (bytes as f64 / found * 1000.0) as u64;
    at += Duration::from_millis(trip);
    ack(&mut rate, at, trip, bytes);
    assert!(rate.frame_budget(FPS) >= budget * 95 / 100);
}
