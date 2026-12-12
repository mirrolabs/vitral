// SPDX-License-Identifier: AGPL-3.0-only
//! The frames fingers make, and when, as a fake desktop records them.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use vitral_proto::touch::{CANCEL, DOWN, MOVE, UP};

use super::player::{FIRST_UPDATE, HELD_EVERY, SHORTEST};
use super::report::SUMMARY_EVERY;
use super::*;
use crate::input::Area;

/// A desktop that records each frame played, at its millisecond, and
/// refuses those it is told to, with their error codes.
struct Desk {
    now: Rc<Cell<Instant>>,
    start: Instant,
    frames: Vec<(u64, Vec<Contact>)>,
    refuse: VecDeque<Option<u32>>,
    reinits: usize,
}

impl TouchTarget for Desk {
    fn play_frame(&mut self, frame: &[Contact]) -> Result<(), u32> {
        if let Some(code) = self.refuse.pop_front().flatten() {
            return Err(code);
        }
        let at = self.now.get().duration_since(self.start).as_millis() as u64;
        self.frames.push((at, frame.to_vec()));
        Ok(())
    }

    fn reinit_touch(&mut self) -> bool {
        self.reinits += 1;
        true
    }
}

/// A clock that moves only when waited on, or moved by the test.
struct Fake(Rc<Cell<Instant>>);

impl Clock for Fake {
    fn now(&self) -> Instant {
        self.0.get()
    }

    fn sleep(&mut self, d: Duration) {
        self.0.set(self.0.get() + d);
    }
}

fn rig() -> Player<Desk, Fake> {
    let now = Rc::new(Cell::new(Instant::now()));
    let desk = Desk {
        now: Rc::clone(&now),
        start: now.get(),
        frames: Vec::new(),
        refuse: VecDeque::new(),
        reinits: 0,
    };
    let mut p = Player::new(desk, Fake(now));
    p.shown(
        r"\\.\DISPLAY7",
        Area {
            x: 3833,
            y: -7,
            width: 2560,
            height: 1600,
        },
    );
    p
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn after(p: &mut Player<Desk, Fake>, d: Duration) {
    p.clock_mut().sleep(d);
}

fn finger(p: &mut Player<Desk, Fake>, theirs: u32, phase: u8, at: (i32, i32)) -> bool {
    p.event(theirs, phase, at, 20, &mut |_| {})
}

/// Each frame: its millisecond, and each contact's id and phase.
fn played(p: &Player<Desk, Fake>) -> Vec<(u64, Vec<(u32, Phase)>)> {
    p.target()
        .frames
        .iter()
        .map(|(t, f)| (*t, f.iter().map(|c| (c.id, c.phase)).collect()))
        .collect()
}

#[test]
fn a_tap_whose_down_and_up_arrive_together_is_down_held_up() {
    let mut p = rig();
    assert!(finger(&mut p, 7, DOWN, (3900, 412)));
    assert!(finger(&mut p, 7, UP, (3900, 412)));
    let first = FIRST_UPDATE.as_millis() as u64;
    let shortest = SHORTEST.as_millis() as u64;
    assert_eq!(
        played(&p),
        [
            (0, vec![(0, Phase::Down)]),
            (first, vec![(0, Phase::Held)]),
            (shortest, vec![(0, Phase::Up)]),
        ]
    );
    // The up is where the frame before left the finger.
    let frames = &p.target().frames;
    assert!(frames.iter().all(|(_, f)| (f[0].x, f[0].y) == (3900, 412)));
    assert!(p.is_empty());
}

#[test]
fn a_tap_as_a_person_makes_it_keeps_its_length_and_is_held_in_between() {
    let mut p = rig();
    finger(&mut p, 1, DOWN, (10, 10));
    // Nothing is due before HELD_EVERY.
    after(&mut p, ms(30));
    assert!(p.tick());
    assert_eq!(played(&p).len(), 1);
    after(&mut p, HELD_EVERY - ms(30));
    assert!(p.tick());
    after(&mut p, ms(30));
    finger(&mut p, 1, UP, (10, 10));
    let held = HELD_EVERY.as_millis() as u64;
    assert_eq!(
        played(&p),
        [
            (0, vec![(0, Phase::Down)]),
            (held, vec![(0, Phase::Held)]),
            (held + 30, vec![(0, Phase::Up)]),
        ]
    );
}

#[test]
fn a_short_tap_with_no_update_gets_one_before_it_lifts() {
    let mut p = rig();
    finger(&mut p, 1, DOWN, (10, 10));
    after(&mut p, ms(25));
    finger(&mut p, 1, UP, (10, 10));
    let shortest = SHORTEST.as_millis() as u64;
    assert_eq!(
        played(&p),
        [
            (0, vec![(0, Phase::Down)]),
            (25, vec![(0, Phase::Held)]),
            (shortest, vec![(0, Phase::Up)]),
        ]
    );
}

#[test]
fn a_double_tap_is_two_whole_contacts_under_two_identifiers() {
    let mut p = rig();
    for _ in 0..2 {
        finger(&mut p, 9, DOWN, (50, 60));
        finger(&mut p, 9, UP, (50, 60));
    }
    let phases: Vec<(u32, Phase)> = played(&p).into_iter().flat_map(|(_, f)| f).collect();
    assert_eq!(
        phases,
        [
            (0, Phase::Down),
            (0, Phase::Held),
            (0, Phase::Up),
            (1, Phase::Down),
            (1, Phase::Held),
            (1, Phase::Up),
        ]
    );
}

#[test]
fn a_finger_held_still_is_said_to_be_there_well_within_100_ms() {
    let mut p = rig();
    finger(&mut p, 1, DOWN, (10, 10));
    // Other input keeps the loop busy every 10 ms: the ticks still come.
    for _ in 0..50 {
        after(&mut p, ms(10));
        assert!(p.tick());
        assert!(p.wait().is_some_and(|w| w <= HELD_EVERY));
    }
    finger(&mut p, 1, UP, (10, 10));
    let times: Vec<u64> = played(&p).iter().map(|(t, _)| *t).collect();
    assert!(times.windows(2).all(|w| w[1] - w[0] <= 50), "{times:?}");
    assert_eq!(played(&p).len(), 2 + 500 / 50);
    assert_eq!(played(&p).last().unwrap().1, [(0, Phase::Up)]);
}

#[test]
fn a_drag_lifts_where_it_last_moved() {
    let mut p = rig();
    finger(&mut p, 1, DOWN, (100, 100));
    for i in 1..=5 {
        after(&mut p, ms(8));
        finger(&mut p, 1, MOVE, (100 + 10 * i, 100));
    }
    after(&mut p, ms(8));
    finger(&mut p, 1, UP, (999, 999));
    let frames = &p.target().frames;
    let (_, last) = frames.last().unwrap();
    let (_, before) = &frames[frames.len() - 2];
    assert_eq!(last[0].phase, Phase::Up);
    assert_eq!((last[0].x, last[0].y), (150, 100));
    assert_eq!((before[0].x, before[0].y), (150, 100));
    // No extra update: the moves were updates.
    assert_eq!(frames.len(), 7);
}

#[test]
fn fingers_together_are_in_every_frame_and_lift_one_by_one() {
    let mut p = rig();
    finger(&mut p, 70, DOWN, (10, 10));
    finger(&mut p, 71, DOWN, (50, 50));
    // Both lift in the same batch.
    finger(&mut p, 70, UP, (10, 10));
    finger(&mut p, 71, UP, (50, 50));
    let phases: Vec<Vec<(u32, Phase)>> = played(&p).into_iter().map(|(_, f)| f).collect();
    assert_eq!(
        phases,
        [
            vec![(0, Phase::Down)],
            vec![(0, Phase::Held), (1, Phase::Down)],
            vec![(0, Phase::Up), (1, Phase::Held)],
            vec![(1, Phase::Up)],
        ]
    );
    let times: Vec<u64> = played(&p).iter().map(|(t, _)| *t).collect();
    assert!(times[2] >= SHORTEST.as_millis() as u64);
}

#[test]
fn a_second_down_of_a_finger_lifts_it_first() {
    let mut p = rig();
    finger(&mut p, 3, DOWN, (10, 10));
    // Its up was lost.
    finger(&mut p, 3, DOWN, (20, 20));
    finger(&mut p, 3, UP, (20, 20));
    let phases: Vec<(u32, Phase)> = played(&p).into_iter().flat_map(|(_, f)| f).collect();
    assert_eq!(
        phases,
        [
            (0, Phase::Down),
            (0, Phase::Held),
            (0, Phase::Up),
            (1, Phase::Down),
            (1, Phase::Held),
            (1, Phase::Up),
        ]
    );
    assert!(p
        .lines()
        .iter()
        .any(|l| l.contains("touched again without lifting")));
}

#[test]
fn a_frame_too_soon_is_played_again() {
    let mut p = rig();
    p.target_mut().refuse = VecDeque::from([None, Some(NOT_READY), Some(NOT_READY)]);
    finger(&mut p, 1, DOWN, (10, 10));
    after(&mut p, ms(60));
    finger(&mut p, 1, UP, (10, 10));
    let phases: Vec<(u32, Phase)> = played(&p).into_iter().flat_map(|(_, f)| f).collect();
    assert_eq!(phases, [(0, Phase::Down), (0, Phase::Held), (0, Phase::Up)]);
    assert_eq!(p.target().reinits, 0);
}

#[test]
fn a_refused_up_is_said_with_its_error_and_takes_every_finger_away() {
    let mut p = rig();
    finger(&mut p, 1, DOWN, (3900, 412));
    after(&mut p, ms(60));
    // The update before the up goes; the up is refused.
    p.target_mut().refuse = VecDeque::from([None, Some(87)]);
    assert!(!finger(&mut p, 1, UP, (3900, 412)));
    assert!(p.is_empty());
    assert_eq!(p.target().reinits, 1);
    let last = &p.target().frames.last().unwrap().1;
    assert_eq!(last[0].phase, Phase::Cancel);
    let lines = p.lines();
    assert!(lines.iter().any(|l| l.contains("error 87")), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("lost")), "{lines:?}");
}

#[test]
fn a_refused_down_tries_again_then_with_the_pointer_placed_there() {
    let mut p = rig();
    p.target_mut().refuse = VecDeque::from([Some(5), None, Some(5), None]);
    let mut nudges = Vec::new();
    assert!(p.event(1, DOWN, (500, 300), 18, &mut |at| nudges.push(at)));
    assert_eq!(nudges, [(500, 300)]);
    assert_eq!(p.count(), 1);
    let last = &p.target().frames.last().unwrap().1;
    assert_eq!(last[0].phase, Phase::Down);
    // A down tried again is not lost.
    assert!(!p.lines().iter().any(|l| l.contains("lost")));
}

#[test]
fn strange_fingers_change_nothing_and_an_eleventh_is_left_out() {
    let mut p = rig();
    assert!(finger(&mut p, 1, MOVE, (0, 0)));
    assert!(finger(&mut p, 1, UP, (0, 0)));
    assert!(finger(&mut p, 1, CANCEL, (0, 0)));
    assert!(played(&p).is_empty());
    assert!(p.lines().iter().any(|l| l.contains("not touching")));
    for theirs in 0..MOST {
        finger(&mut p, theirs, DOWN, (0, 0));
    }
    let before = played(&p).len();
    assert!(finger(&mut p, 99, DOWN, (0, 0)));
    assert_eq!(played(&p).len(), before);
    assert_eq!(p.count(), MOST as usize);
}

#[test]
fn a_finger_taken_back_is_cancelled_where_it_was() {
    let mut p = rig();
    finger(&mut p, 1, DOWN, (50, 50));
    finger(&mut p, 1, CANCEL, (0, 0));
    let last = &p.target().frames.last().unwrap().1;
    assert_eq!((last[0].phase, last[0].x), (Phase::Cancel, 50));
    assert!(p.is_empty());
}

#[test]
fn twenty_taps_are_each_said_and_counted_in_the_summary() {
    let mut p = rig();
    for i in 0..20 {
        finger(&mut p, i, DOWN, (3900, 412));
        after(&mut p, ms(50 + (i as u64 * 37) % 71));
        finger(&mut p, i, UP, (3900, 412));
        after(&mut p, ms(450));
        p.tick();
    }
    after(&mut p, SUMMARY_EVERY);
    p.tick();
    let lines = p.lines();
    let contacts = lines.iter().filter(|l| l.contains(" up at ")).count();
    assert_eq!(contacts, 20, "{lines:?}");
    assert!(lines[0].contains(r"on \\.\DISPLAY7 (3833,-7 2560x1600; 67,419 on it)"));
    let summaries: Vec<&String> = lines.iter().filter(|l| l.contains("taps sent")).collect();
    let all: String = summaries.iter().map(|s| s.as_str()).collect();
    assert!(all.contains("injected, 0 failed"), "{all}");
    let sent: u32 = summaries
        .iter()
        .filter_map(|s| {
            s.split(" taps sent")
                .next()?
                .rsplit(' ')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .sum();
    assert_eq!(sent, 20, "{summaries:?}");
    // Nothing more is due once fingers rest.
    assert_eq!(p.wait(), None);
}

#[test]
fn identifiers_go_round_and_stay_below_most() {
    let mut f = Fingers::default();
    let now = Instant::now();
    let a = f.touch(1, (0, 0), 0, now).unwrap();
    assert_eq!(f.touching[a].id, 0);
    f.remove(a);
    let b = f.touch(2, (0, 0), 0, now).unwrap();
    assert_eq!(
        f.touching[b].id, 1,
        "a contact just lifted is not reused at once"
    );
    for theirs in 3..12 {
        f.touch(theirs, (0, 0), 0, now).unwrap();
    }
    assert!(f.touch(12, (0, 0), 0, now).is_none());
    assert!(f.touching.iter().all(|t| t.id < MOST));
}

#[test]
fn the_log_says_how_far_a_contact_went_from_where_it_touched() {
    let mut p = rig();
    finger(&mut p, 1, DOWN, (4118, 42));
    after(&mut p, ms(30));
    finger(&mut p, 1, MOVE, (4138, 63));
    after(&mut p, ms(30));
    finger(&mut p, 1, MOVE, (4120, 44));
    finger(&mut p, 1, UP, (4120, 44));
    let lines = p.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains(" up at ") && l.contains("29 px at most from where it touched")),
        "{lines:?}"
    );
}
