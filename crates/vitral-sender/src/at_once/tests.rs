// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: input played while the screen's thread takes
//! nothing, as while it codes a frame; what holds input back; refusals.

use std::sync::mpsc;
use std::time::Duration;

use vitral_engine::{Engine, EngineConfig};
use vitral_proto::{caps, touch, Message, Role, VERSION};

use super::*;
use crate::played::{Desktop, Played};

mod linked;

/// Long enough for any thread to have played what it was given.
const WITHIN: Duration = Duration::from_secs(5);

/// A desktop that says what it plays.
struct Recorder(mpsc::Sender<Message>);

impl Desktop for Recorder {
    fn play(&mut self, msg: Message) -> crate::Result<()> {
        let _ = self.0.send(msg);
        Ok(())
    }
}

/// An engine greeted by a receiver of every feature, taking input (or
/// not, as a link that only views) and fingers, with output 0.
fn engine(input: bool) -> Engine {
    let mut e = Engine::new(EngineConfig {
        accept_input: input,
        accept_touch: true,
        accept_pen: true,
        ..EngineConfig::default()
    });
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: caps::ALL,
    })
    .unwrap();
    e.add_output(0, 100, 100, 60_000).unwrap();
    e
}

/// A link into the thread, the screen's side of it, what the desktop
/// played, the tap, and the input thread, which must outlive the test.
struct Rig {
    link: mpsc::SyncSender<Came>,
    screen: mpsc::Receiver<Came>,
    desktop: mpsc::Receiver<Message>,
    tap: Tap,
    _played: Played,
}

fn rig(engine: &Engine) -> Rig {
    let (played_to, desktop) = mpsc::channel();
    let played = Played::start("test", Recorder(played_to)).unwrap();
    let (link, from_link) = mpsc::sync_channel(64);
    let (to_screen, screen) = mpsc::sync_channel(64);
    let wake: Waker = Arc::new(|| {});
    let tap = start(
        from_link,
        to_screen,
        engine.input_gate(),
        played.feed(),
        ("test", wake),
    )
    .map_err(|(_, e)| e)
    .unwrap();
    Rig {
        link,
        screen,
        desktop,
        tap,
        _played: played,
    }
}

impl Rig {
    fn send(&self, msg: Message) {
        self.link.send(Came::now(msg)).unwrap();
    }

    /// What became of the next message the screen's thread takes.
    fn fate(&self) -> (Message, Fate) {
        let came = self.screen.recv_timeout(WITHIN).unwrap();
        (came.heard.1, came.fate)
    }

    fn played(&self) -> Message {
        self.desktop.recv_timeout(WITHIN).unwrap()
    }

    fn nothing_played(&self) {
        let none = self.desktop.recv_timeout(Duration::from_millis(100));
        assert!(none.is_err(), "played {none:?}");
    }
}

fn finger(id: u32, phase: u8, x: i32) -> Message {
    Message::Touch {
        output: 0,
        id,
        phase,
        x,
        y: 0,
        size: 0,
    }
}

fn key(key: u32) -> Message {
    Message::Key { key, pressed: true }
}

#[test]
fn input_reaches_the_desktop_in_order_while_the_screen_takes_nothing() {
    let e = engine(true);
    let rig = rig(&e);
    let fingers = [
        finger(1, touch::DOWN, 0),
        finger(2, touch::DOWN, 50),
        finger(1, touch::MOVE, 5),
        finger(2, touch::MOVE, 55),
        finger(1, touch::UP, 5),
        finger(2, touch::UP, 55),
    ];
    for msg in &fingers {
        rig.send(msg.clone());
    }
    // The screen's thread has taken nothing yet, as while it codes a frame;
    // each finger's touch, moves and lift reach the desktop in order.
    let mut played = Vec::new();
    while !(played.contains(&fingers[4]) && played.contains(&fingers[5])) {
        played.push(rig.played());
    }
    for id in [1, 2] {
        let own = |m: &&Message| matches!(m, Message::Touch { id: i, .. } if *i == id);
        let theirs: Vec<_> = fingers.iter().filter(own).collect();
        let reached: Vec<_> = played.iter().filter(own).collect();
        assert_eq!(reached.first(), theirs.first(), "the touch stays");
        assert_eq!(reached.last(), theirs.last(), "the lift stays");
        assert!(reached.len() >= 2);
    }
    // The screen's thread then takes each, played, in the order it came.
    for msg in fingers {
        assert_eq!(rig.fate(), (msg, Fate::Played));
    }
    // Played through the gate, the fingers lifted are the engine's no more.
    let mut e = e;
    assert_eq!(e.release_held(), []);
}

#[test]
fn a_link_that_only_views_has_its_input_wait_for_the_screen() {
    let rig = rig(&engine(false));
    rig.send(key(30));
    assert_eq!(rig.fate(), (key(30), Fate::Holds));
    rig.nothing_played();
}

#[test]
fn input_before_the_first_output_waits_for_the_screen() {
    let mut e = Engine::new(EngineConfig {
        accept_input: true,
        ..EngineConfig::default()
    });
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: caps::ALL,
    })
    .unwrap();
    let rig = rig(&e);
    rig.send(key(30));
    assert_eq!(rig.fate(), (key(30), Fate::Holds));
    rig.nothing_played();
}

#[test]
fn input_after_features_waits_until_the_screen_took_them_and_it() {
    let rig = rig(&engine(true));
    let features = Message::Features { caps: 0 };
    rig.send(features.clone());
    rig.send(key(30));
    assert_eq!(rig.fate(), (features, Fate::Holds));
    assert_eq!(rig.fate(), (key(30), Fate::Holds));
    rig.nothing_played();
    // Taken, and played by the screen's thread: what follows goes at once.
    rig.tap.taken(2);
    rig.send(key(31));
    assert_eq!(rig.played(), key(31));
    assert_eq!(rig.fate(), (key(31), Fate::Played));
}

fn ack(seq: u64) -> Message {
    Message::Ack {
        output: 0,
        seq,
        sent_us: 0,
    }
}

#[test]
fn acks_of_frames_sent_and_checks_wait_without_holding_input_back() {
    let mut e = Engine::new(EngineConfig {
        accept_input: true,
        checks: true,
        ..EngineConfig::default()
    });
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: caps::ALL,
    })
    .unwrap();
    e.add_output(0, 100, 100, 60_000).unwrap();
    e.commit(0, 0).unwrap();
    let rig = rig(&e);
    let check = Message::Check {
        output: 0,
        seq: 1,
        hash: 0,
    };
    for msg in [ack(1), check.clone(), key(30)] {
        rig.send(msg);
    }
    assert_eq!(rig.played(), key(30));
    assert_eq!(rig.fate(), (ack(1), Fate::Waits));
    assert_eq!(rig.fate(), (check, Fate::Waits));
    assert_eq!(rig.fate(), (key(30), Fate::Played));
}

#[test]
fn input_after_a_message_that_may_end_the_link_waits_for_the_screen() {
    let mut e = engine(true);
    e.commit(0, 0).unwrap();
    // Each may end the link on the screen's thread: an acknowledgement of a
    // frame not sent or of an output not declared, a check not negotiated,
    // a report not negotiated, a screen size said twice.
    let ending = [
        ack(2),
        Message::Ack {
            output: 1,
            seq: 1,
            sent_us: 0,
        },
        Message::Check {
            output: 0,
            seq: 1,
            hash: 0,
        },
        Message::Report { text: "hi".into() },
        Message::ScreenSize {
            width: 10,
            height: 10,
        },
    ];
    for msg in ending {
        let rig = rig(&e);
        rig.send(msg.clone());
        rig.send(key(30));
        assert_eq!(rig.fate(), (msg, Fate::Holds));
        assert_eq!(rig.fate(), (key(30), Fate::Holds));
        rig.nothing_played();
        // The screen's thread ends the link as it takes it: the tap closes
        // before what held input back is counted out, and nothing plays.
        rig.tap.close();
        rig.tap.taken(2);
        // Input after the close either reaches the screen's thread held, or
        // is not taken at all once the thread has seen the close; it never
        // plays.
        rig.send(key(31));
        if let Ok(came) = rig.screen.recv_timeout(Duration::from_millis(200)) {
            assert_eq!((came.heard.1, came.fate), (key(31), Fate::Holds));
        }
        rig.nothing_played();
    }
}

#[test]
fn refused_input_ends_the_link_and_nothing_after_it_plays() {
    let rig = rig(&engine(true));
    // Not an input event code: the engine refuses it, as it would refuse
    // it on the screen's thread.
    rig.send(key(0x400));
    rig.send(key(30));
    let refusal = engine(true).check_input(&key(0x400)).unwrap_err();
    assert_eq!(rig.fate(), (key(0x400), Fate::Refused(refusal.to_string())));
    assert_eq!(rig.fate(), (key(30), Fate::Holds));
    rig.nothing_played();
}

#[test]
fn a_pen_not_negotiated_is_refused_at_once() {
    let rig = rig(&engine(true));
    let pen = Message::Pen {
        output: 0,
        phase: vitral_proto::pen::HOVER,
        x: 1,
        y: 1,
        pressure: 0,
        tilt_x: 0,
        tilt_y: 0,
        twist: 0,
        buttons: 0,
    };
    rig.send(pen.clone());
    assert!(matches!(rig.fate(), (_, Fate::Refused(_))));
    rig.nothing_played();
}

#[test]
fn nothing_plays_once_the_receiver_went() {
    let rig = rig(&engine(true));
    rig.tap.close();
    rig.send(key(30));
    assert_eq!(rig.fate(), (key(30), Fate::Holds));
    rig.nothing_played();
}

/// A desktop that takes nothing until `go` is dropped.
struct Stuck(mpsc::Receiver<()>);

impl Desktop for Stuck {
    fn play(&mut self, _msg: Message) -> crate::Result<()> {
        let _ = self.0.recv();
        Ok(())
    }
}

#[test]
fn input_the_desktop_has_no_room_for_ends_the_link() {
    let (go, wait) = mpsc::channel();
    let played = Played::start("test", Stuck(wait)).unwrap();
    let (link, from_link) = mpsc::sync_channel(64);
    let (to_screen, screen) = mpsc::sync_channel(64);
    let gate = engine(true).input_gate();
    let wake: Waker = Arc::new(|| {});
    let _tap = start(from_link, to_screen, gate, played.feed(), ("test", wake))
        .map_err(|(_, e)| e)
        .unwrap();
    let flood = 2 * crate::played::MAX_WAITING;
    std::thread::spawn(move || {
        for i in 0..flood {
            let pressed = i % 2 == 0;
            let _ = link.send(Came::now(Message::Key { key: 30, pressed }));
        }
    });
    let fates: Vec<Fate> = (0..flood)
        .map(|_| screen.recv_timeout(WITHIN).unwrap().fate)
        .collect();
    let refused = fates
        .iter()
        .position(|f| matches!(f, Fate::Refused(_)))
        .expect("a flood the desktop cannot take ends the link");
    assert!(refused >= crate::played::MAX_WAITING, "{refused}");
    assert!(fates[..refused].iter().all(|f| *f == Fate::Played));
    assert!(fates[refused + 1..].iter().all(|f| *f == Fate::Holds));
    drop(go);
}
