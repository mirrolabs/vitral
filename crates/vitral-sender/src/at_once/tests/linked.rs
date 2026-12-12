// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's input over a real link: played while the screen's thread
//! takes nothing, then taken by it, played, and not played again; and the
//! input of a link that only views refused as it always was.

use std::net::{TcpListener, TcpStream};
use std::thread;

use clap::Parser;
use vitral_engine::EngineError;
use vitral_receiver_core::{Limits, Receiver};
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{self, Side, TerminalPairing};
use vitral_transport::MessageWriter;

use super::*;
use crate::{ConnectedReceiver, LinkArgs};

const CODE: &str = "271828";

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    link: LinkArgs,
}

/// The receiver's side: greets, sends `input`, then what `more` brings,
/// and keeps the link open until `more` is dropped.
fn receive(listener: TcpListener, input: Vec<Message>, more: mpsc::Receiver<Vec<Message>>) {
    let (stream, _) = listener.accept().unwrap();
    let mut trust = TrustStore::in_memory();
    let mut pairing = TerminalPairing {
        preset: Some(CODE.into()),
    };
    let me = Identity::generate().unwrap();
    let link =
        secure::establish(stream, Side::Receiver, &me, &mut trust, &mut pairing, "pad").unwrap();
    let mut writer = link.writer;
    let receiver = Receiver::with_caps(Limits::default(), caps::ALL & !caps::MORE);
    writer.send(&receiver.hello()).unwrap();
    let mut input = Some(input);
    while let Some(batch) = input.take().or_else(|| more.recv_timeout(WITHIN).ok()) {
        for msg in batch {
            writer.send(&msg).unwrap();
        }
        writer.flush().unwrap();
    }
}

/// A receiver greeted over a real link that sends `input` once greeted,
/// then what is sent on the channel; with `--view-only` among `flags`, one
/// that only views.
fn linked(flags: &[&str], input: Vec<Message>) -> (ConnectedReceiver, mpsc::Sender<Vec<Message>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (done, wait) = mpsc::channel();
    thread::spawn(move || receive(listener, input, wait));
    let mut args = Args::parse_from(["test"].iter().chain(flags)).link;
    args.touch = true;
    let me = Identity::generate().unwrap();
    let mut trust = TrustStore::in_memory();
    let mut pairing = TerminalPairing {
        preset: Some(CODE.into()),
    };
    let stream = TcpStream::connect(addr).unwrap();
    let link =
        secure::establish(stream, Side::Sender, &me, &mut trust, &mut pairing, "pc").unwrap();
    let wake: Waker = Arc::new(|| {});
    let mut receiver =
        ConnectedReceiver::greet(link, "test", "a test", &args, &wake, None).unwrap();
    receiver.engine.add_output(0, 100, 100, 60_000).unwrap();
    (receiver, done)
}

/// What the screen's thread takes: each message, and whether it was played.
fn take(receiver: &mut ConnectedReceiver) -> crate::Result<Vec<(Message, bool)>> {
    let mut taken = Vec::new();
    receiver.pass_input_heard(&mut |msg, _, played| taken.push((msg, played)))?;
    Ok(taken)
}

#[test]
fn input_plays_while_a_frame_is_coded_and_is_then_only_noted() {
    let fingers = vec![
        finger(1, touch::DOWN, 0),
        finger(1, touch::MOVE, 5),
        finger(1, touch::UP, 5),
    ];
    let (mut receiver, done) = linked(&[], fingers.clone());
    let (played_to, desktop) = mpsc::channel();
    let played = Played::start("test", Recorder(played_to)).unwrap();
    receiver.play_at_once(played.feed(), "test").unwrap();
    // The receiver sends as the screen's thread codes a frame: it takes
    // nothing until the input has reached the desktop.
    let mut reached = Vec::new();
    while !reached.contains(&fingers[2]) {
        reached.push(desktop.recv_timeout(WITHIN).unwrap());
    }
    assert_eq!(reached.first(), fingers.first());
    // Then the screen's thread takes each, already played, in order: for
    // where the hand acts, not to play again.
    let mut taken = Vec::new();
    while taken.len() < fingers.len() {
        taken.extend(take(&mut receiver).unwrap());
    }
    let played_all = fingers.into_iter().map(|m| (m, true)).collect::<Vec<_>>();
    assert_eq!(taken, played_all);
    assert!(desktop.recv_timeout(Duration::from_millis(100)).is_err());
    assert_eq!(receiver.engine.release_held(), []);
    drop(done);
}

#[test]
fn a_link_that_only_views_is_refused_its_input_as_before() {
    let (mut receiver, done) = linked(&["--view-only"], vec![key(30)]);
    let (played_to, desktop) = mpsc::channel();
    let played = Played::start("test", Recorder(played_to)).unwrap();
    receiver.play_at_once(played.feed(), "test").unwrap();
    let expected = EngineError::UnexpectedMessage("key").to_string();
    let refused = loop {
        match take(&mut receiver) {
            Ok(taken) => assert_eq!(taken, []),
            Err(e) => break e.to_string(),
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(refused, expected);
    assert!(desktop.recv_timeout(Duration::from_millis(100)).is_err());
    drop(done);
}

#[test]
fn input_after_an_ack_that_ends_the_link_never_plays() {
    // No frame was sent: the acknowledgement ends the link.
    let bad = Message::Ack {
        output: 0,
        seq: 1,
        sent_us: 0,
    };
    let (mut receiver, more) = linked(&[], vec![bad, key(30)]);
    let (played_to, desktop) = mpsc::channel();
    let played = Played::start("test", Recorder(played_to)).unwrap();
    receiver.play_at_once(played.feed(), "test").unwrap();
    let ended = loop {
        match take(&mut receiver) {
            Ok(taken) => assert_eq!(taken, []),
            Err(e) => break e.to_string(),
        }
        thread::sleep(Duration::from_millis(5));
    };
    let expected = EngineError::InvalidAck { output: 0, seq: 1 }.to_string();
    assert_eq!(ended, expected);
    // Nor what comes once the screen's thread found that the link ends.
    more.send(vec![key(31)]).unwrap();
    assert!(desktop.recv_timeout(Duration::from_millis(200)).is_err());
    drop(more);
}

#[test]
fn input_played_as_it_comes_cannot_be_passed_to_be_played_again() {
    let (mut receiver, more) = linked(&[], vec![key(30)]);
    let (played_to, desktop) = mpsc::channel();
    let played = Played::start("test", Recorder(played_to)).unwrap();
    receiver.play_at_once(played.feed(), "test").unwrap();
    assert_eq!(desktop.recv_timeout(WITHIN).unwrap(), key(30));
    let mut again = Vec::new();
    assert!(receiver.pass_input(&mut |msg| again.push(msg)).is_err());
    assert_eq!(again, []);
    let taken = loop {
        let taken = take(&mut receiver).unwrap();
        if !taken.is_empty() {
            break taken;
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(taken, [(key(30), true)]);
    drop(more);
}

#[test]
fn an_acknowledgement_sent_again_is_taken_and_times_nothing() {
    let ack = |seq| Message::Ack {
        output: 0,
        seq,
        sent_us: 0,
    };
    let (mut receiver, more) = linked(&["--stats"], Vec::new());
    for _ in 0..2 {
        receiver.engine.commit(0, 0).unwrap();
    }
    // The page acknowledges frame 2, then, hearing nothing, again
    // (`vitral-web`'s `ack_again`), then an older one.
    more.send(vec![ack(2), ack(2), ack(1)]).unwrap();
    let deadline = Instant::now() + WITHIN;
    while receiver.engine.unacknowledged(0) > 0 || receiver.stats.round_trip.is_empty() {
        assert!(Instant::now() < deadline, "the acknowledgement never came");
        take(&mut receiver).unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(Duration::from_millis(100));
    take(&mut receiver).unwrap();
    assert_eq!(receiver.engine.frame_seqs(0), Some((2, 2)));
    assert_eq!(receiver.stats.round_trip.len(), 1, "timed once");
    drop(more);
}
