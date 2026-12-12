// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::rate::{DRAIN, START, UNDER};

const FPS: u32 = 60;

fn sent(bytes: usize) -> Sent {
    Sent {
        bytes,
        limited: false,
    }
}

#[test]
fn the_rate_is_shared_by_need() {
    let total = 1000.0;
    // Alone, a part has it all.
    assert_eq!(level(total, &[]), total);
    // Beside a part that needs all it may have, half; beside two, a third.
    assert_eq!(level(total, &[f64::INFINITY]), 500.0);
    let third = level(total, &[f64::INFINITY, f64::INFINITY]);
    assert!((third - total / 3.0).abs() < 1e-9, "{third}");
    // A still screen takes little: the rest is for the part that changes.
    assert_eq!(level(total, &[4.0]), 996.0);
    // A part that needs less than an even share gets what it needs; the
    // rest goes evenly to those that need more.
    assert_eq!(level(total, &[100.0, f64::INFINITY]), 450.0);
    // Parts that need little leave the rest whole.
    assert_eq!(level(total, &[100.0, 200.0]), 700.0);
}

#[test]
fn a_link_of_one_part_takes_the_whole_rate() {
    let alone = Shared::default();
    let rate = Rate::default();
    let now = Instant::now();
    assert_eq!(alone.frame_budget(FPS, now), rate.frame_budget(FPS));
    alone.sent(now, 900_000, true, 900_000);
    assert_eq!(alone.share(now), 1.0);
    assert_eq!(alone.frame_budget(FPS, now), rate.frame_budget(FPS));
}

#[test]
fn screens_that_change_share_the_frame_and_a_still_one_takes_little() {
    let start = Instant::now();
    let first = Shared::default();
    let second = first.another();
    let whole = Rate::default().frame_budget(FPS);
    // Both still: either may take all of it as it starts to change.
    assert_eq!(first.frame_budget(FPS, start), whole);
    assert_eq!(second.frame_budget(FPS, start), whole);
    // The first changes, more than a frame carries: the second, still,
    // could take only half of the frame now.
    first.sent(start, whole, true, whole);
    assert_eq!(second.frame_budget(FPS, start), whole / 2);
    // The second sends little, its frames all it had: the first may take
    // nearly all, less what the second sends of late.
    let mut at = start;
    for _ in 0..10 {
        at += Duration::from_millis(16);
        second.sent(at, 1_000, false, 0);
    }
    let need = 10.0 * 1_000.0 / NEED_OVER.as_secs_f64();
    let expected = whole as f64 * (1.0 - need / START);
    let budget = first.frame_budget(FPS, at) as f64;
    assert!((budget - expected).abs() <= 1.0, "{budget} for {expected}");
    // Long still: its old frames no longer count.
    let later = at + NEED_OVER * 2;
    first.sent(later, whole, true, whole);
    assert_eq!(first.frame_budget(FPS, later), whole);
    // Both changing: half each.
    second.sent(later, whole, true, whole);
    assert_eq!(first.frame_budget(FPS, later), whole / 2);
    assert_eq!(second.frame_budget(FPS, later), whole / 2);
    // A part that went leaves the whole frame to the others.
    drop(second);
    assert_eq!(first.frame_budget(FPS, later), whole);
    assert_eq!(first.share(later), 1.0);
}

#[test]
fn every_part_feeds_the_one_rate_with_all_bytes_on_their_way() {
    let start = Instant::now();
    let first = Shared::default();
    let second = first.another();
    // The second has 200 kB on their way; the first's frames queue.
    second.sent(start, 200_000, false, 200_000);
    let first_frame = Sent {
        bytes: 50_000,
        limited: true,
    };
    first.acked(start, 10_000, first_frame, FPS, 0);
    for k in 1..=3 {
        let at = start + Duration::from_millis(20 * k);
        first.acked(at, 60_000, sent(50_000), FPS, 100_000);
    }
    // The queue drains: the rate falls below what arrives by what both
    // parts have on their way, and both parts' frames follow it.
    let drain = 300_000.0 / DRAIN.as_secs_f64();
    let expected = UNDER * START - drain;
    assert!(
        (first.bytes_per_second() - expected).abs() < 1.0,
        "{}",
        first.bytes_per_second()
    );
    assert_eq!(second.bytes_per_second(), first.bytes_per_second());
    let budget = second.frame_budget(FPS, start + Duration::from_millis(60));
    assert!(budget < Rate::default().frame_budget(FPS) / 2, "{budget}");
}
