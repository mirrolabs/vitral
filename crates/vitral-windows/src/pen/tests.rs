// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`], with a pen that records what it is given.

use std::collections::VecDeque;

use vitral_engine::pen::{thin, Sample, Step};
use vitral_proto::{pen, Message};

use super::{pressure, Inject, Stylus};
use crate::input::Area;

/// Records the steps it plays; refuses those listed in `refuse`, once each.
#[derive(Default)]
struct Record {
    played: Vec<(Step, i32, i32, u16)>,
    refuse: Vec<Step>,
    restarts: usize,
}

impl Inject for Record {
    fn inject(&mut self, step: Step, at: &Sample) -> bool {
        if let Some(i) = self.refuse.iter().position(|&s| s == step) {
            self.refuse.remove(i);
            return false;
        }
        self.played.push((step, at.x, at.y, at.pressure));
        true
    }

    fn restart(&mut self) {
        self.restarts += 1;
    }
}

const AREA: Area = Area {
    x: 1920,
    y: -100,
    width: 1280,
    height: 800,
};

fn sample(phase: u8, x: i32, y: i32, pressure: u16) -> Message {
    Message::Pen {
        output: 0,
        phase,
        x,
        y,
        pressure,
        tilt_x: 10,
        tilt_y: 0,
        twist: 0,
        buttons: 0,
    }
}

fn steps(stylus: &Stylus<Record>) -> Vec<Step> {
    stylus.into.played.iter().map(|p| p.0).collect()
}

#[test]
fn a_stroke_is_played_in_order_inside_its_monitor() {
    let mut s = Stylus::new(Record::default());
    // Touching from away: it comes near first.
    s.play(&sample(pen::DOWN, 10, 20, 30_000), AREA);
    s.play(&sample(pen::MOVE, 99_999, -5, 60_000), AREA);
    assert!(s.touches());
    s.play_held(AREA);
    s.play(&sample(pen::OUT, 0, 0, 0), AREA);
    assert!(!s.touches());
    assert_eq!(
        s.into.played,
        [
            (Step::Hover, 1930, -80, 0),
            (Step::Down, 1930, -80, 30_000),
            (Step::Move, 3199, -100, 60_000),
            (Step::Move, 3199, -100, 60_000),
            // Going away while touching lifts first, where it was.
            (Step::Up, 3199, -100, 0),
            (Step::Out, 3199, -100, 0),
        ]
    );
    // Away, nothing is said again, and moves without touching do nothing.
    s.play_held(AREA);
    s.play(&sample(pen::MOVE, 1, 1, 1), AREA);
    s.play(&sample(pen::UP, 1, 1, 0), AREA);
    assert_eq!(s.into.played.len(), 6);
}

#[test]
fn a_hovering_pen_is_not_said_again_and_goes_away_with_its_receivers() {
    let mut s = Stylus::new(Record::default());
    s.play(&sample(pen::HOVER, 5, 5, 0), AREA);
    s.play_held(AREA);
    s.away(AREA);
    s.away(AREA);
    assert_eq!(steps(&s), [Step::Hover, Step::Out]);
}

#[test]
fn a_refused_move_is_dropped_but_a_refused_touch_starts_the_pen_again() {
    let mut s = Stylus::new(Record {
        refuse: vec![Step::Move, Step::Down],
        ..Record::default()
    });
    s.play(&sample(pen::HOVER, 0, 0, 0), AREA);
    // Refused: the pen starts again, away.
    s.play(&sample(pen::DOWN, 1, 1, 9), AREA);
    assert_eq!(s.into.restarts, 1);
    assert!(!s.touches());
    // The next touch begins anew, from near.
    s.play(&sample(pen::DOWN, 2, 2, 9), AREA);
    // A refused move is only a point less.
    s.play(&sample(pen::MOVE, 3, 3, 9), AREA);
    s.play(&sample(pen::MOVE, 4, 4, 9), AREA);
    assert_eq!(s.into.restarts, 1);
    assert_eq!(
        steps(&s),
        [Step::Hover, Step::Hover, Step::Down, Step::Move]
    );
    assert!(s.touches());
}

#[test]
fn a_burst_of_samples_is_thinned_but_keeps_its_touch_and_lift() {
    // As the input thread does: what waits is thinned, then played.
    let mut queued: VecDeque<Message> = [sample(pen::DOWN, 0, 0, 100)]
        .into_iter()
        .chain((1..=40).map(|x| sample(pen::MOVE, x, 0, 100)))
        .chain([sample(pen::UP, 40, 0, 0)])
        .chain((41..=60).map(|x| sample(pen::HOVER, x, 0, 0)))
        .collect();
    let mut s = Stylus::new(Record::default());
    while let Some(first) = queued.pop_front() {
        for m in thin(first, &mut queued) {
            s.play(&m, AREA);
        }
    }
    let played = &s.into.played;
    assert_eq!(steps(&s).iter().filter(|&&st| st == Step::Down).count(), 1);
    assert_eq!(steps(&s).iter().filter(|&&st| st == Step::Up).count(), 1);
    let moves: Vec<i32> = played
        .iter()
        .filter(|p| p.0 == Step::Move)
        .map(|p| p.1 - AREA.x)
        .collect();
    assert_eq!(moves, (33..=40).collect::<Vec<_>>());
    // Of the hovering that follows, the latest.
    assert_eq!(played.last(), Some(&(Step::Hover, AREA.x + 60, AREA.y, 0)));
}

#[test]
fn pressure_spans_what_windows_takes() {
    assert_eq!(pressure(0), 0);
    assert_eq!(pressure(u16::MAX), 1024);
    assert_eq!(pressure(u16::MAX / 2), 512);
    assert_eq!(pressure(32), 1);
    assert!((0..=u16::MAX).all(|p| pressure(p) <= 1024));
}
