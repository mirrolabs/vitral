// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use std::collections::VecDeque;

use vitral_proto::{pen, Message};

use super::{replaces, thin, Pen, Sample, Step, KEEP_TOUCHING};

fn msg(phase: u8, x: i32, pressure: u16) -> Message {
    on(0, phase, x, pressure, 0)
}

fn on(output: u16, phase: u8, x: i32, pressure: u16, buttons: u8) -> Message {
    Message::Pen {
        output,
        phase,
        x,
        y: 10,
        pressure,
        tilt_x: 20,
        tilt_y: -30,
        twist: 45,
        buttons,
    }
}

fn steps(pen: &mut Pen, m: &Message) -> Vec<Step> {
    pen.apply(m).into_iter().map(|(step, _)| step).collect()
}

#[test]
fn a_stroke_goes_as_a_tablet_gives_it() {
    let mut p = Pen::default();
    assert_eq!(p.last(), None);
    assert_eq!(steps(&mut p, &msg(pen::HOVER, 1, 0)), [Step::Hover]);
    let down = p.apply(&msg(pen::DOWN, 2, 30_000));
    assert_eq!(down.len(), 1);
    let (step, at) = down[0];
    assert_eq!(step, Step::Down);
    assert_eq!(
        at,
        Sample {
            x: 2,
            y: 10,
            pressure: 30_000,
            tilt_x: 20,
            tilt_y: -30,
            twist: 45,
            barrel: false,
            eraser: false,
        }
    );
    assert!(p.touches());
    assert_eq!(steps(&mut p, &msg(pen::MOVE, 3, 40_000)), [Step::Move]);
    // Held still, it is said again as it was, pressure and all.
    assert_eq!(
        p.last().map(|(s, at)| (s, at.pressure)),
        Some((Step::Move, 40_000))
    );
    let up = p.apply(&msg(pen::UP, 4, 9));
    assert_eq!(up[0].0, Step::Up);
    assert_eq!(up[0].1.pressure, 0, "a pen that lifts presses nothing");
    assert_eq!(
        p.last().map(|(s, at)| (s, at.pressure)),
        Some((Step::Hover, 0))
    );
    let out = p.apply(&msg(pen::OUT, 999, 0));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, Step::Out);
    assert_eq!(out[0].1.x, 4, "it leaves from where it was");
    assert_eq!(p.last(), None);
}

#[test]
fn missing_phases_are_made_up_and_impossible_ones_ignored() {
    let mut p = Pen::default();
    // A pen that moves or lifts without touching does nothing.
    assert_eq!(steps(&mut p, &msg(pen::MOVE, 1, 100)), []);
    assert_eq!(steps(&mut p, &msg(pen::UP, 1, 0)), []);
    assert_eq!(steps(&mut p, &msg(pen::OUT, 1, 0)), []);
    // A pen that touches from away first comes near.
    assert_eq!(
        steps(&mut p, &msg(pen::DOWN, 1, 100)),
        [Step::Hover, Step::Down]
    );
    // Touching again is moving.
    assert_eq!(steps(&mut p, &msg(pen::DOWN, 2, 100)), [Step::Move]);
    // Hovering while touching first lifts.
    let lifted = p.apply(&msg(pen::HOVER, 3, 500));
    assert_eq!(
        lifted.iter().map(|s| s.0).collect::<Vec<_>>(),
        [Step::Up, Step::Hover]
    );
    assert!(lifted.iter().all(|(_, at)| at.pressure == 0));
    assert_eq!(steps(&mut p, &msg(pen::UP, 3, 0)), []);
    assert_eq!(steps(&mut p, &msg(pen::MOVE, 3, 10)), []);
    assert_eq!(steps(&mut p, &msg(pen::DOWN, 3, 10)), [Step::Down]);
    // Going away while touching first lifts.
    assert_eq!(
        p.away().iter().map(|s| s.0).collect::<Vec<_>>(),
        [Step::Up, Step::Out]
    );
    assert_eq!(p.away(), []);
    // Other messages are not a pen's.
    let key = Message::Key {
        key: 30,
        pressed: true,
    };
    assert_eq!(p.apply(&key), []);
}

#[test]
fn values_are_brought_within_their_ranges_and_buttons_read() {
    let mut p = Pen::default();
    let wild = Message::Pen {
        output: 0,
        phase: pen::DOWN,
        x: i32::MIN,
        y: i32::MAX,
        pressure: u16::MAX,
        tilt_x: i8::MIN,
        tilt_y: i8::MAX,
        twist: u16::MAX,
        buttons: u8::MAX,
    };
    let (_, at) = *p.apply(&wild).last().unwrap();
    assert_eq!((at.tilt_x, at.tilt_y), (-90, 90));
    assert_eq!(at.twist, 359);
    assert_eq!(at.pressure, u16::MAX);
    assert!(at.barrel && at.eraser);
    // The position is the deliverer's to limit to its screen.
    assert_eq!((at.x, at.y), (i32::MIN, i32::MAX));
}

#[test]
fn only_hovering_and_moving_samples_replace_each_other() {
    let barrel = |phase| on(0, phase, 0, 0, pen::BARREL);
    let elsewhere = on(1, pen::MOVE, 0, 0, 0);
    assert!(replaces(&msg(pen::MOVE, 1, 5), &msg(pen::MOVE, 2, 6)));
    assert!(replaces(&msg(pen::HOVER, 1, 0), &msg(pen::HOVER, 2, 0)));
    assert!(!replaces(&msg(pen::HOVER, 1, 0), &msg(pen::MOVE, 2, 0)));
    assert!(!replaces(&msg(pen::MOVE, 1, 0), &barrel(pen::MOVE)));
    assert!(!replaces(&msg(pen::MOVE, 1, 0), &elsewhere));
    for phase in [pen::DOWN, pen::UP, pen::OUT] {
        assert!(!replaces(&msg(phase, 1, 0), &msg(phase, 2, 0)));
    }
}

#[test]
fn a_queue_is_thinned_but_never_loses_a_touch_or_a_lift() {
    let xs = |run: &[Message]| -> Vec<i32> {
        run.iter()
            .map(|m| match *m {
                Message::Pen { x, .. } => x,
                _ => -1,
            })
            .collect()
    };
    // Hovering: the latest only; what follows stays queued.
    let mut queued: VecDeque<Message> = (1..5)
        .map(|x| msg(pen::HOVER, x, 0))
        .chain([msg(pen::DOWN, 5, 9)])
        .chain((6..30).map(|x| msg(pen::MOVE, x, 9)))
        .chain([msg(pen::UP, 30, 0), msg(pen::OUT, 30, 0)])
        .collect();
    assert_eq!(xs(&thin(msg(pen::HOVER, 0, 0), &mut queued)), [4]);
    let down = queued.pop_front().unwrap();
    assert_eq!(xs(&thin(down, &mut queued)), [5]);
    // Touching: the latest few.
    let first = queued.pop_front().unwrap();
    let kept = thin(first, &mut queued);
    assert_eq!(kept.len(), KEEP_TOUCHING);
    assert_eq!(xs(&kept), (22..30).collect::<Vec<_>>());
    // The lift and the going away, each as it is.
    let up = queued.pop_front().unwrap();
    assert_eq!(xs(&thin(up, &mut queued)), [30]);
    assert_eq!(queued.len(), 1);
    // A short run goes whole, and other input as it is.
    let mut few: VecDeque<Message> = (1..3).map(|x| msg(pen::MOVE, x, 1)).collect();
    assert_eq!(xs(&thin(msg(pen::MOVE, 0, 1), &mut few)), [0, 1, 2]);
    let key = Message::Key {
        key: 1,
        pressed: true,
    };
    let mut after: VecDeque<Message> = [msg(pen::MOVE, 1, 1)].into();
    assert_eq!(thin(key.clone(), &mut after), [key]);
    assert_eq!(after.len(), 1);
}
