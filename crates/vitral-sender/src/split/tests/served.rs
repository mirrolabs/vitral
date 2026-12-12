// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver that announces two screens, over a real link: the sender
//! splits it, serves each part from a screen of its own (stand-ins for the
//! monitors a desktop adds), and the receiver composes two outputs, each of
//! its screen's identifier and size, each showing its own screen.

use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use vitral_proto::{caps, Message, Screen};
use vitral_receiver_core::{Event, Limits, Receiver};
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{self, Side, TerminalPairing};
use vitral_transport::{MessageReader, MessageWriter};

use crate::screen::pixels::{bgra, update};
use crate::screen::{self, Input, Latest, Screen as Recorded, Serving};
use crate::split::LAYERS;
use crate::video::VideoSettings;
use crate::{ConnectedReceiver, LinkArgs};

const CODE: &str = "481516";

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    link: LinkArgs,
}

/// Input that goes nowhere.
struct Nowhere;

impl Input for Nowhere {
    fn deliver(&self, _: Message) -> crate::Result<()> {
        Ok(())
    }
}

/// A screen recorded once, all of one colour.
fn recorded(size: (u32, u32), colour: [u8; 4]) -> Latest {
    let latest = Latest::default();
    let bytes = colour.repeat(size.0 as usize * size.1 as usize);
    latest.record_with(size, Instant::now(), |screen, rows| {
        update(&bytes, (size.0 as usize, 0, 0), screen, rows, bgra)
    });
    latest
}

/// The receiver's side: greets, announces `screens`, and composes what
/// comes until every output in `wanted` shows its colour; returns the
/// outputs it was told about, with their sizes, and whether they did.
fn receive(
    listener: &TcpListener,
    screens: Vec<Screen>,
    wanted: &[(u16, u32)],
) -> (Vec<(u16, u32, u32)>, bool) {
    let (stream, _) = listener.accept().unwrap();
    let me = Identity::generate().unwrap();
    let mut pairing = TerminalPairing {
        preset: Some(CODE.into()),
    };
    let mut trust = TrustStore::in_memory();
    let link = secure::establish(
        stream,
        Side::Receiver,
        &me,
        &mut trust,
        &mut pairing,
        "board",
    )
    .unwrap();
    let (mut writer, mut reader) = (link.writer, link.reader);
    let mut receiver = Receiver::with_caps(
        Limits::default(),
        caps::ALL & !caps::VIDEO & !caps::AUDIO_OPUS,
    );
    writer.send(&receiver.hello()).unwrap();
    // Its display's rate first, as a page says it, then its screens.
    writer.send(&Message::DisplayRate { hz: 120 }).unwrap();
    writer.send(&Message::Screens { screens }).unwrap();
    writer.flush().unwrap();
    let mut outputs = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        let Some(msg) = reader.recv().unwrap() else {
            break;
        };
        match receiver.handle(msg).unwrap() {
            Some(Event::OutputConfigured {
                output,
                width,
                height,
                ..
            }) => outputs.push((output, width, height)),
            Some(Event::Frame {
                output,
                seq,
                sent_us,
            }) => {
                writer
                    .send(&Message::Ack {
                        output,
                        seq,
                        sent_us,
                    })
                    .unwrap();
                writer.flush().unwrap();
            }
            _ => {}
        }
        let shows = |&(output, colour): &(u16, u32)| {
            receiver
                .output(output)
                .is_some_and(|o| o.pixels.iter().all(|&p| p & 0xff_ffff == colour))
        };
        if wanted.iter().all(shows) {
            return (outputs, true);
        }
    }
    (outputs, false)
}

#[test]
fn two_screens_of_a_receiver_are_two_outputs_of_its_link() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    // The main screen, then one to its left: placed main first.
    let main = Screen {
        id: 4,
        width: 64,
        height: 48,
        scale: 100,
        x: 0,
        y: 0,
    };
    let left = Screen {
        id: 9,
        width: 32,
        height: 40,
        scale: 200,
        x: -64,
        y: 0,
    };
    let wanted = [(4, 0x10_20_30), (9, 0x40_50_60)];
    let board = thread::spawn(move || receive(&listener, vec![main, left], &wanted));

    let args = Args::parse_from(["test", "--once"]).link;
    let me = Identity::generate().unwrap();
    let mut trust = TrustStore::in_memory();
    let mut pairing = TerminalPairing {
        preset: Some(CODE.into()),
    };
    let stream = TcpStream::connect(addr).unwrap();
    let link = secure::establish(
        stream,
        Side::Sender,
        &me,
        &mut trust,
        &mut pairing,
        "computer",
    )
    .unwrap();
    let wake: crate::Waker = std::sync::Arc::new(|| {});
    let mut receiver =
        ConnectedReceiver::greet(link, "test", "a test", &args, &wake, None).unwrap();
    assert_eq!(
        receiver
            .wait_for_screen_size(Duration::from_secs(5))
            .unwrap(),
        Some((64, 48))
    );
    assert_eq!(receiver.screens.as_ref().map(Vec::len), Some(2));
    assert_eq!(receiver.display_rate, Some(120));

    let parts = receiver.split().unwrap();
    let described: Vec<_> = parts
        .iter()
        .map(|p| (p.place(), p.output(), p.screen_size, p.is_main()))
        .collect();
    assert_eq!(
        described,
        [(0, 4, Some((64, 48)), true), (1, 9, Some((32, 40)), false)]
    );
    assert_eq!(parts[1].layer(1), LAYERS + 1);
    assert_eq!(parts[1].display_rate, Some(120), "each part takes the rate");

    // Each part served by a screen of its own, of its size: the stand-ins
    // for the monitors a desktop adds for it.
    let serving = Serving {
        program: "test",
        sends_cursor: false,
        max_in_flight: 3,
        stats: false,
        once: true,
        video: VideoSettings {
            acceleration: None,
            fps: 60,
            steady: false,
        },
        window_aware: false,
    };
    let colours = [[0x30, 0x20, 0x10, 0], [0x60, 0x50, 0x40, 0]];
    let mut screens = Vec::new();
    for (part, colour) in parts.into_iter().zip(colours) {
        let latest = std::sync::Arc::new(recorded(part.screen_size.unwrap(), colour));
        let (arrivals, arrived) = mpsc::channel();
        let (left, _) = mpsc::channel();
        arrivals.send(part).unwrap();
        let screen = Recorded {
            input: Nowhere,
            latest: std::sync::Arc::clone(&latest),
            windows: None,
        };
        screens.push((
            latest,
            arrivals,
            thread::spawn(move || screen::serve(screen, arrived, left, serving)),
        ));
    }
    let (mut outputs, shown) = board.join().unwrap();
    assert!(shown, "each output shows its own screen");
    outputs.sort();
    assert_eq!(outputs, [(4, 64, 48), (9, 32, 40)]);
    // The receiver left: the main part goes, and the other with it.
    for (latest, arrivals, thread) in screens {
        drop(arrivals);
        latest.wake();
        thread.join().unwrap().unwrap();
    }
}
