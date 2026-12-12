// SPDX-License-Identifier: AGPL-3.0-only
//! The gestures, finger by finger.

use super::*;

#[test]
fn a_trembling_tap_clicks_where_it_touched() {
    let mut t = Touch::default();
    assert_eq!(
        t.down(1, (100, 50), (40.0, 20.0), 0.0),
        [Act::Move(100, 50)]
    );
    assert!(t.moved(1, (108, 55), (43.0, 22.0), 50.0).is_empty());
    assert_eq!(
        t.up(1, 120.0),
        [Act::Move(100, 50), Act::Press(LEFT), Act::Release(LEFT)]
    );
}

#[test]
fn a_held_touch_right_clicks() {
    let mut t = Touch::default();
    t.down(1, (10, 10), (5.0, 5.0), 0.0);
    assert_eq!(
        t.up(1, LONG_MS + 1.0),
        [Act::Move(10, 10), Act::Press(RIGHT), Act::Release(RIGHT)]
    );
}

#[test]
fn a_sliding_finger_scrolls_with_the_content() {
    let mut t = Touch::default();
    t.down(1, (100, 400), (50.0, 200.0), 0.0);
    // The finger goes up: the content follows, so the wheel goes down.
    assert_eq!(
        t.moved(1, (100, 360), (50.0, 180.0), 20.0),
        [Act::Wheel(0, 80)]
    );
    assert_eq!(
        t.moved(1, (100, 340), (50.0, 170.0), 40.0),
        [Act::Wheel(0, 40)]
    );
    // Lifted while moving: it goes on by itself.
    match t.up(1, 45.0)[..] {
        [Act::Fling(x, y)] => assert!(x == 0.0 && y > 0.0, "{x} {y}"),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_slide_that_stopped_does_not_fling() {
    let mut t = Touch::default();
    t.down(1, (100, 400), (50.0, 200.0), 0.0);
    t.moved(1, (100, 360), (50.0, 180.0), 20.0);
    assert!(t.up(1, 500.0).is_empty());
}

#[test]
fn a_held_finger_that_moves_drags_from_where_it_touched() {
    let mut t = Touch::default();
    t.down(1, (10, 10), (5.0, 5.0), 0.0);
    assert_eq!(
        t.moved(1, (60, 10), (30.0, 5.0), LONG_MS + 10.0),
        [Act::Press(LEFT), Act::Move(60, 10)]
    );
    assert_eq!(
        t.moved(1, (80, 10), (40.0, 5.0), LONG_MS + 30.0),
        [Act::Move(80, 10)]
    );
    assert_eq!(t.up(1, 900.0), [Act::Release(LEFT)]);
}

#[test]
fn two_fingers_that_tap_right_click() {
    let mut t = Touch::default();
    t.down(1, (100, 100), (50.0, 50.0), 0.0);
    assert!(t.down(2, (160, 100), (80.0, 50.0), 20.0).is_empty());
    assert_eq!(
        t.up(1, 150.0),
        [Act::Move(100, 100), Act::Press(RIGHT), Act::Release(RIGHT)]
    );
    assert!(t.up(2, 160.0).is_empty());
    // Then a new gesture starts afresh.
    assert_eq!(t.down(3, (5, 5), (2.0, 2.0), 300.0), [Act::Move(5, 5)]);
}

#[test]
fn two_fingers_that_spread_zoom_in() {
    let mut t = Touch::default();
    t.down(1, (100, 100), (50.0, 50.0), 0.0);
    t.down(2, (200, 100), (100.0, 50.0), 10.0);
    // The spread grows by half: three steps of 12 %.
    let acts = t.moved(2, (250, 100), (125.0, 50.0), 60.0);
    let ins = acts.iter().filter(|a| **a == Act::Wheel(0, -120)).count();
    assert_eq!(ins, 3, "{acts:?}");
    assert_eq!(acts.first(), Some(&Act::Key(CTRL, true)));
    assert_eq!(acts.last(), Some(&Act::Key(CTRL, false)));
    // No right click after a pinch.
    assert!(t.up(2, 200.0).is_empty());
    assert!(t.up(1, 210.0).is_empty());
}

#[test]
fn a_cancelled_drag_releases() {
    let mut t = Touch::default();
    t.down(3, (10, 10), (5.0, 5.0), 0.0);
    t.moved(3, (60, 10), (30.0, 5.0), LONG_MS + 10.0);
    assert_eq!(t.cancel(3), [Act::Release(LEFT)]);
    assert!(t.up(3, 900.0).is_empty());
}

#[test]
fn noisy_burst_before_lift_is_smoothed_and_capped() {
    let mut t = Touch::default();
    t.down(1, (100, 900), (50.0, 450.0), 0.0);
    // Steady slow scroll: 16 px over 16 ms.
    t.moved(1, (100, 884), (50.0, 442.0), 16.0);
    t.moved(1, (100, 868), (50.0, 434.0), 32.0);
    // Sudden coalesced 0 ms burst of 200 px right before lifting.
    t.moved(1, (100, 668), (50.0, 334.0), 32.0);
    match t.up(1, 33.0)[..] {
        [Act::Fling(x, y)] => {
            assert_eq!(x, 0.0);
            assert!(
                y > 0.0 && y <= MAX_FLING_SPEED + 1e-6,
                "fling speed {y} must stay capped at {MAX_FLING_SPEED}"
            );
        }
        ref other => panic!("expected capped fling, got {other:?}"),
    }
}

#[test]
fn cancel_all_releases_active_drag_and_clears_scrolling() {
    let mut t = Touch::default();
    t.down(1, (10, 10), (5.0, 5.0), 0.0);
    t.moved(1, (60, 10), (30.0, 5.0), LONG_MS + 10.0);
    assert_eq!(t.cancel_all(), [Act::Release(LEFT)]);
    assert!(t.cancel_all().is_empty());

    t.down(2, (100, 400), (50.0, 200.0), 1000.0);
    t.moved(2, (100, 360), (50.0, 180.0), 1020.0);
    assert!(t.cancel_all().is_empty());
    assert!(t.up(2, 1025.0).is_empty());
}

/// Fingers on a computer that scrolls by their distance.
fn by_fingers() -> Touch {
    let mut t = Touch::default();
    t.set_finger_scroll(true);
    t
}

#[test]
fn a_finger_scroll_goes_as_far_as_the_finger_and_ends_when_it_lifts() {
    let mut t = by_fingers();
    t.down(1, (500, 400), (250.0, 200.0), 0.0);
    // Within the tap's slop: nothing yet.
    assert!(t.moved(1, (496, 400), (248.0, 200.0), 10.0).is_empty());
    // Past it: the whole way from where it touched, in output pixels.
    assert_eq!(
        t.moved(1, (470, 390), (235.0, 195.0), 20.0),
        [Act::Scroll(30.0, 10.0)]
    );
    assert_eq!(
        t.moved(1, (400, 391), (200.0, 195.5), 36.0),
        [Act::Scroll(70.0, -1.0)]
    );
    // Lifted while moving: no fling of the page's; the computer's programs
    // go on by themselves.
    assert_eq!(t.up(1, 40.0), [Act::ScrollEnd]);
    // A touch while they may still go on stops them, and does not click.
    assert_eq!(
        t.down(2, (10, 10), (5.0, 5.0), 100.0),
        [Act::ScrollEnd, Act::Move(10, 10)]
    );
    assert!(t.up(2, 150.0).is_empty());
    // The next tap clicks.
    assert_eq!(t.down(3, (10, 10), (5.0, 5.0), 300.0), [Act::Move(10, 10)]);
    assert_eq!(
        t.up(3, 350.0),
        [Act::Move(10, 10), Act::Press(LEFT), Act::Release(LEFT)]
    );
}

#[test]
fn after_a_slide_that_stopped_or_long_ago_a_tap_clicks() {
    let mut t = by_fingers();
    t.down(1, (100, 400), (50.0, 200.0), 0.0);
    t.moved(1, (100, 360), (50.0, 180.0), 20.0);
    // Held still before it lifts: nothing goes on.
    assert_eq!(t.up(1, 500.0), [Act::ScrollEnd]);
    assert_eq!(t.down(2, (10, 10), (5.0, 5.0), 600.0), [Act::Move(10, 10)]);
    assert_eq!(t.up(2, 650.0).len(), 3);
    // Lifted while moving, but touched again once it all stopped.
    t.down(1, (100, 400), (50.0, 200.0), 1000.0);
    t.moved(1, (100, 360), (50.0, 180.0), 1020.0);
    assert_eq!(t.up(1, 1025.0), [Act::ScrollEnd]);
    assert_eq!(
        t.down(2, (10, 10), (5.0, 5.0), 1025.0 + COAST_MS),
        [Act::Move(10, 10)]
    );
    assert_eq!(t.up(2, 1100.0 + COAST_MS).len(), 3);
}

#[test]
fn the_scrolls_add_up_to_the_finger_s_travel() {
    let mut t = by_fingers();
    t.down(1, (900, 300), (450.0, 150.0), 0.0);
    let mut travelled = 0.0;
    for i in 1..=60 {
        let x = 900 - i * 10;
        let now = f64::from(i) * 16.0;
        for act in t.moved(1, (x, 300), (f64::from(x) / 2.0, 150.0), now) {
            match act {
                Act::Scroll(dx, dy) => {
                    assert_eq!(dy, 0.0);
                    travelled += dx;
                }
                other => panic!("{other:?}"),
            }
        }
    }
    assert_eq!(travelled, 600.0);
    assert_eq!(t.up(1, 61.0 * 16.0), [Act::ScrollEnd]);
}

#[test]
fn a_finger_scroll_ends_when_taken_away_or_joined_by_a_second_finger() {
    let mut t = by_fingers();
    t.down(1, (100, 400), (50.0, 200.0), 0.0);
    t.moved(1, (100, 360), (50.0, 180.0), 20.0);
    assert_eq!(t.cancel(1), [Act::ScrollEnd]);
    assert!(t.up(1, 40.0).is_empty());

    t.down(1, (100, 400), (50.0, 200.0), 100.0);
    t.moved(1, (100, 360), (50.0, 180.0), 120.0);
    assert_eq!(
        t.down(2, (200, 400), (100.0, 200.0), 130.0),
        [Act::ScrollEnd]
    );
    t.up(2, 200.0);
    t.up(1, 210.0);

    t.down(1, (100, 400), (50.0, 200.0), 300.0);
    t.moved(1, (100, 360), (50.0, 180.0), 320.0);
    assert_eq!(t.cancel_all(), [Act::ScrollEnd]);
    assert!(t.cancel_all().is_empty());
}

#[test]
fn without_finger_scroll_nothing_ends_a_scroll() {
    let mut t = Touch::default();
    t.down(1, (100, 400), (50.0, 200.0), 0.0);
    t.moved(1, (100, 360), (50.0, 180.0), 20.0);
    assert!(t.cancel(1).is_empty());
}
