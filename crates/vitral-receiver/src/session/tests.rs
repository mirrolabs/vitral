// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: a receiver of two screens composes the two outputs
//! a sender makes for them, each for its screen, and acknowledges both; a
//! receiver of one shows the first only; deltas are announced unless
//! declined.

use std::io;
use std::sync::Mutex;

use clap::Parser;
use vitral_proto::{caps, Encoding, Message, Rect, Role, VERSION};

use super::Session;
use crate::{Args, Shared};

/// What the receiver sends back.
#[derive(Default)]
struct Sent(Vec<Message>);

impl vitral_transport::MessageWriter for Sent {
    fn send(&mut self, msg: &Message) -> io::Result<usize> {
        self.0.push(msg.clone());
        Ok(0)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn close(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A sender's frame of `output`: one layer of its own, of `size`, all
/// `colour`.
fn screen(output: u16, layer: u32, size: (u32, u32), colour: u32) -> Vec<Message> {
    let pixels: Vec<u8> = (0..size.0 * size.1)
        .flat_map(|_| colour.to_le_bytes())
        .collect();
    vec![
        Message::OutputConfig {
            output,
            width: size.0,
            height: size.1,
            refresh_mhz: 60_000,
        },
        Message::LayerCreate {
            layer,
            output,
            width: size.0,
            height: size.1,
        },
        Message::LayerPlace {
            layer,
            x: 0,
            y: 0,
            z: 0,
            visible: true,
        },
        Message::LayerUpdate {
            layer,
            rect: Rect::new(0, 0, size.0, size.1),
            encoding: Encoding::Raw,
            data: pixels,
        },
    ]
}

/// Runs a session of a receiver started with `args` through a sender
/// that makes outputs 0 and 1, their frames interleaved as two parts of a
/// link send them.
fn run(args: &[&str]) -> (Shared, Vec<Message>) {
    let args = Args::parse_from(args);
    let shared = Mutex::new(Shared::default());
    let writer = Mutex::new(Sent::default());
    {
        let mut session = Session::new(&writer, &args, &shared);
        let hello = Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: caps::SCREENS | caps::SCREEN_SIZE,
        };
        session.apply(hello).unwrap();
        let first = screen(0, 1, (8, 4), 0x00_11_22_33);
        let second = screen(1, 17, (4, 6), 0x00_44_55_66);
        let commit = |output| Message::Commit {
            output,
            seq: 1,
            sent_us: 5,
        };
        for (a, b) in first.into_iter().zip(second) {
            session.apply(a).unwrap();
            session.apply(b).unwrap();
        }
        session.apply(commit(1)).unwrap();
        session.apply(commit(0)).unwrap();
    }
    let sent = writer.into_inner().unwrap().0;
    (shared.into_inner().unwrap(), sent)
}

#[test]
fn a_receiver_of_two_screens_composes_both_outputs() {
    let (shared, sent) = run(&["vitral-receiver", "--headless", "--screens", "8x4,4x6"]);
    let shown: Vec<_> = shared
        .pictures
        .iter()
        .map(|(&o, p)| {
            (
                o,
                p.width,
                p.height,
                p.pixels
                    .iter()
                    .all(|&px| px & 0xff_ffff == [0x11_22_33, 0x44_55_66][usize::from(o)]),
            )
        })
        .collect();
    assert_eq!(shown, [(0, 8, 4, true), (1, 4, 6, true)]);
    let acked: Vec<u16> = sent
        .iter()
        .filter_map(|m| match m {
            Message::Ack { output, .. } => Some(*output),
            _ => None,
        })
        .collect();
    assert_eq!(acked, [1, 0]);
    assert_eq!(shared.negotiated & caps::SCREENS, caps::SCREENS);
}

#[test]
fn a_receiver_of_one_screen_shows_the_first_output_only() {
    let (shared, sent) = run(&["vitral-receiver", "--headless"]);
    assert_eq!(shared.output, Some(0));
    assert_eq!(shared.pictures.keys().copied().collect::<Vec<_>>(), [0]);
    // Both are acknowledged all the same.
    let acks = sent
        .iter()
        .filter(|m| matches!(m, Message::Ack { .. }))
        .count();
    assert_eq!(acks, 2);
    assert_eq!(
        shared.negotiated & caps::SCREENS,
        0,
        "one screen announces no screens"
    );
}

#[test]
fn deltas_are_announced_in_the_second_word_unless_declined() {
    // The messages sent back once a sender with a second word greets.
    let greeted = |args: &[&str]| {
        let args = Args::parse_from(args);
        let shared = Mutex::new(Shared::default());
        let writer = Mutex::new(Sent::default());
        let mut session = Session::new(&writer, &args, &shared);
        session
            .apply(Message::Hello {
                version: VERSION,
                role: Role::Sender,
                caps: caps::ALL,
            })
            .unwrap();
        let more = Message::Features {
            caps: caps::more::DELTA,
        };
        let applied = session
            .apply(more)
            .map(|_| session.receiver.negotiated_more());
        (writer.into_inner().unwrap().0, applied)
    };
    let (sent, negotiated) = greeted(&["vitral-receiver", "--headless"]);
    let features = Message::Features {
        caps: caps::more::DELTA,
    };
    assert_eq!(sent.first(), Some(&features));
    assert_eq!(negotiated.ok(), Some(caps::more::DELTA));
    // Declined: no second word, and the sender's is a protocol error.
    let (sent, negotiated) = greeted(&["vitral-receiver", "--headless", "--disable", "delta"]);
    assert!(!sent.iter().any(|m| matches!(m, Message::Features { .. })));
    assert!(negotiated.is_err());
}
