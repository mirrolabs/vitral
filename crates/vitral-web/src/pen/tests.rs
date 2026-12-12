// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use vitral_proto::{pen, Message};

use super::{Happened, Kind, Mode, Pens, Reading, PALM_MS};

fn reading(happened: Happened, kind: Kind, at: Option<(i32, i32)>, buttons: u16) -> Reading {
    Reading {
        happened,
        kind,
        id: if kind == Kind::Pen { 7 } else { 1 },
        at,
        buttons,
        pressure: if buttons & 1 != 0 { 0.25 } else { 0.0 },
        tilt_x: 30,
        tilt_y: -100,
        twist: 370,
    }
}

fn stylus(happened: Happened, at: (i32, i32), buttons: u16) -> Reading {
    reading(happened, Kind::Pen, Some(at), buttons)
}

/// The phases sent, with where.
fn phases(send: &[Message]) -> Vec<(u8, i32, i32)> {
    send.iter()
        .map(|m| match *m {
            Message::Pen { phase, x, y, .. } => (phase, x, y),
            _ => panic!("not a pen: {m:?}"),
        })
        .collect()
}

fn taken() -> Pens {
    let mut p = Pens::default();
    p.connected(true);
    p
}

#[test]
fn a_pen_hovers_touches_lifts_and_goes() {
    let mut p = taken();
    let hover = p.read(&stylus(Happened::Moved, (5, 6), 0), 3, 0.0);
    assert!(hover.handled && !hover.palm);
    assert_eq!(phases(&hover.send), [(pen::HOVER, 5, 6)]);
    let down = p.read(&stylus(Happened::Down, (7, 8), 1), 3, 1.0);
    assert!(
        down.palm,
        "a pen that touches takes back the palm's fingers"
    );
    assert_eq!(
        down.send,
        [Message::Pen {
            output: 3,
            phase: pen::DOWN,
            x: 7,
            y: 8,
            pressure: 16_384,
            tilt_x: 30,
            tilt_y: -90,
            twist: 10,
            buttons: 0,
        }]
    );
    let moved = p.read(&stylus(Happened::Moved, (9, 9), 1), 3, 2.0);
    assert_eq!(phases(&moved.send), [(pen::MOVE, 9, 9)]);
    // Dragged off the picture, it stays at its edge, where it last was.
    let off = p.read(&reading(Happened::Moved, Kind::Pen, None, 1), 3, 3.0);
    assert_eq!(phases(&off.send), [(pen::MOVE, 9, 9)]);
    let up = p.read(&stylus(Happened::Up, (9, 9), 0), 3, 4.0);
    assert_eq!(phases(&up.send), [(pen::UP, 9, 9)]);
    assert!(matches!(up.send[0], Message::Pen { pressure: 0, .. }));
    let gone = p.read(&stylus(Happened::Gone, (0, 0), 0), 3, 5.0);
    assert_eq!(phases(&gone.send), [(pen::OUT, 9, 9)]);
    // Gone again: nothing more.
    assert!(p
        .read(&stylus(Happened::Gone, (0, 0), 0), 3, 6.0)
        .send
        .is_empty());
}

#[test]
fn the_barrel_button_and_the_eraser_go_with_the_pen() {
    let mut p = taken();
    // The barrel button pressed while hovering is not a touch.
    let barrel = p.read(&stylus(Happened::Down, (1, 1), 2), 0, 0.0);
    assert!(matches!(
        barrel.send[..],
        [Message::Pen {
            phase: pen::HOVER,
            buttons: pen::BARREL,
            pressure: 0,
            ..
        }]
    ));
    // The eraser end touches: button 5, buttons 32.
    let erase = p.read(&stylus(Happened::Down, (1, 1), 32), 0, 1.0);
    assert!(matches!(
        erase.send[..],
        [Message::Pen {
            phase: pen::DOWN,
            buttons: pen::ERASER,
            ..
        }]
    ));
}

#[test]
fn fingers_are_a_palm_while_a_pen_touches_or_was_just_near() {
    let mut p = taken();
    let finger = |happened| reading(happened, Kind::Finger, Some((1, 1)), 1);
    // Before any pen, fingers are not the pen's.
    assert_eq!(p.read(&finger(Happened::Down), 0, 0.0), Default::default());
    p.read(&stylus(Happened::Down, (4, 4), 1), 0, 1000.0);
    let palm = p.read(&finger(Happened::Moved), 0, 5000.0);
    assert!(
        palm.handled && palm.send.is_empty(),
        "ignored while it touches"
    );
    p.read(&stylus(Happened::Up, (4, 4), 0), 0, 6000.0);
    assert!(
        p.read(&finger(Happened::Down), 0, 6000.0 + PALM_MS / 2.0)
            .handled
    );
    // A while after the pen was last heard of, fingers are fingers again.
    let later = p.read(&finger(Happened::Down), 0, 6000.0 + PALM_MS + 1.0);
    assert!(!later.handled);
}

#[test]
fn without_the_computer_taking_it_or_switched_off_a_pen_is_as_before() {
    let mut p = Pens::default();
    p.connected(false);
    assert_eq!(
        p.read(&stylus(Happened::Down, (1, 1), 1), 0, 0.0),
        Default::default()
    );
    assert!(p.seen());
    assert!(!p.taken());
    let mut p = taken();
    assert!(p.set_mode(Mode::Off, 0).is_empty());
    assert_eq!(
        p.read(&stylus(Happened::Down, (1, 1), 1), 0, 0.0),
        Default::default()
    );
    let finger = reading(Happened::Down, Kind::Finger, Some((1, 1)), 1);
    assert_eq!(p.read(&finger, 0, 0.0), Default::default());
    // A mouse is never a pen.
    let mut p = taken();
    p.set_mode(Mode::On, 0);
    let mouse = reading(Happened::Down, Kind::Mouse, Some((1, 1)), 1);
    assert_eq!(p.read(&mouse, 0, 0.0), Default::default());
}

#[test]
fn switched_on_one_finger_is_the_pen_and_others_wait() {
    let mut p = taken();
    p.set_mode(Mode::On, 0);
    let finger = |happened, id, at, buttons| Reading {
        id,
        pressure: 0.0,
        ..reading(happened, Kind::Finger, Some(at), buttons)
    };
    let down = p.read(&finger(Happened::Down, 1, (2, 2), 1), 0, 0.0);
    // A finger's pressure, unmeasured, is a middle one.
    assert!(matches!(
        down.send[..],
        [Message::Pen {
            phase: pen::DOWN,
            pressure: 32_768,
            ..
        }]
    ));
    let second = p.read(&finger(Happened::Down, 2, (5, 5), 1), 0, 1.0);
    assert!(second.handled && second.send.is_empty());
    // A finger lifts and goes at once: it has no hover.
    let up = p.read(&finger(Happened::Up, 1, (3, 3), 0), 0, 2.0);
    assert_eq!(phases(&up.send), [(pen::UP, 3, 3), (pen::OUT, 3, 3)]);
    let next = p.read(&finger(Happened::Down, 2, (5, 5), 1), 0, 3.0);
    assert_eq!(phases(&next.send), [(pen::DOWN, 5, 5)]);
    // Switching the mode takes the pen away first.
    assert_eq!(
        phases(&p.set_mode(Mode::Auto, 0)),
        [(pen::UP, 5, 5), (pen::OUT, 5, 5)]
    );
    assert_eq!(p.mode(), Mode::Auto);
}

#[test]
fn a_new_pen_takes_over_and_leaving_the_picture_while_near_is_going() {
    let mut p = taken();
    p.read(&stylus(Happened::Down, (1, 1), 1), 0, 0.0);
    let other = Reading {
        id: 99,
        ..stylus(Happened::Moved, (2, 2), 0)
    };
    let took = p.read(&other, 0, 1.0);
    assert_eq!(
        phases(&took.send),
        [(pen::UP, 1, 1), (pen::OUT, 1, 1), (pen::HOVER, 2, 2)]
    );
    // Leaving the picture while near is going away.
    let off = Reading {
        id: 99,
        ..reading(Happened::Moved, Kind::Pen, None, 0)
    };
    assert_eq!(phases(&p.read(&off, 0, 2.0).send), [(pen::OUT, 2, 2)]);
    assert_eq!(phases(&p.away(0)), []);
}

#[test]
fn only_what_may_be_a_pen_or_a_palm_is_read() {
    let mut p = Pens::default();
    assert!(p.saw() && !p.saw(), "a pen is noted once");
    assert!(!p.wants(Kind::Pen, 0.0), "not taken");
    p.connected(true);
    assert!(p.wants(Kind::Pen, 0.0));
    assert!(!p.wants(Kind::Mouse, 0.0));
    assert!(
        !p.wants(Kind::Finger, 0.0),
        "no pen yet: a finger is a finger"
    );
    p.read(&stylus(Happened::Moved, (1, 1), 0), 0, 100.0);
    assert!(p.wants(Kind::Finger, 100.0 + PALM_MS / 2.0), "a palm");
    assert!(!p.wants(Kind::Finger, 100.0 + PALM_MS * 2.0));
    p.set_mode(Mode::On, 0);
    assert!(p.wants(Kind::Finger, 1e9));
    p.set_mode(Mode::Off, 0);
    assert!(!p.wants(Kind::Pen, 0.0) && !p.wants(Kind::Finger, 0.0));
}

#[test]
fn modes_are_named() {
    assert_eq!(Mode::named(Some("on"), None), Some(Mode::On));
    assert_eq!(Mode::named(None, Some(false)), Some(Mode::Off));
    assert_eq!(Mode::named(Some("auto"), Some(true)), Some(Mode::Auto));
    assert_eq!(Mode::named(Some("pencil"), None), None);
    assert_eq!(Mode::named(None, None), None);
    assert_eq!(Mode::default().name(), "auto");
    assert_eq!(Kind::of("pen"), Kind::Pen);
    assert_eq!(Kind::of("touch"), Kind::Finger);
    assert_eq!(Kind::of(""), Kind::Mouse);
}
