// SPDX-License-Identifier: AGPL-3.0-only
//! The window list over a real link: a screen that serves a desktop's
//! windows tells a receiver that takes them the list, with its own screen
//! marked; the receiver brings a window here, then asks for a window that
//! is not listed, which is ignored without ending the link.

use std::net::{TcpListener, TcpStream};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use vitral_proto::{caps, window_request, Message};
use vitral_receiver_core::{Event, Limits, Receiver};
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{self, Side, TerminalPairing};
use vitral_transport::{MessageReader, MessageWriter};

use super::{window, Fake};
use crate::bring::{Desk, Here};
use crate::screen::{self, Input, Latest, Screen, Serving};
use crate::video::VideoSettings;
use crate::{ConnectedReceiver, LinkArgs};

const CODE: &str = "271828";

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    link: LinkArgs,
}

struct Nowhere;

impl Input for Nowhere {
    fn deliver(&self, _: Message) -> crate::Result<()> {
        Ok(())
    }
}

/// The receiver's side: greets, then, once told the list, brings the
/// window called "Editor" here and asks for window 999; returns the
/// screens' names with which one is here, and the lists it was told.
fn receive(listener: &TcpListener) -> (Vec<(String, bool)>, usize) {
    let (stream, _) = listener.accept().unwrap();
    let me = Identity::generate().unwrap();
    let mut pairing = TerminalPairing {
        preset: Some(CODE.into()),
    };
    let mut trust = TrustStore::in_memory();
    let link =
        secure::establish(stream, Side::Receiver, &me, &mut trust, &mut pairing, "tab").unwrap();
    let (mut writer, mut reader) = (link.writer, link.reader);
    let mut receiver = Receiver::with_caps(Limits::default(), caps::ALL & !caps::VIDEO)
        .with_more_caps(caps::more::WINDOWS);
    writer.send(&receiver.hello()).unwrap();
    writer.flush().unwrap();
    let (mut screens, mut lists) = (Vec::new(), 0);
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        let Some(msg) = reader.recv().unwrap() else {
            break;
        };
        match receiver.handle(msg).unwrap() {
            // The second word of features, right after the greeting.
            Some(Event::Connected { .. }) => writer.send(&receiver.features().unwrap()),
            Some(Event::ScreenOptions { mode, .. }) => {
                assert_eq!(mode, vitral_proto::screen_mode::EXTEND);
                Ok(0)
            }
            Some(Event::Frame {
                output,
                seq,
                sent_us,
            }) => writer.send(&Message::Ack {
                output,
                seq,
                sent_us,
            }),
            Some(Event::WindowList {
                screens: told,
                windows,
            }) => {
                lists += 1;
                screens = told.iter().map(|s| (s.name.clone(), s.here)).collect();
                let editor = windows.iter().find(|w| w.title == "Editor").unwrap();
                if editor.screen != 1 {
                    for (action, id) in [
                        (window_request::BRING, editor.id),
                        (window_request::BRING, 999),
                    ] {
                        let request = Message::WindowRequest {
                            action,
                            id,
                            screen: 0,
                        };
                        writer.send(&request).unwrap();
                    }
                } else {
                    // Here now: done.
                    return (screens, lists);
                }
                Ok(0)
            }
            _ => Ok(0),
        }
        .unwrap();
        writer.flush().unwrap();
    }
    (screens, lists)
}

#[test]
fn a_receiver_brings_a_window_here_over_its_link() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let tablet = thread::spawn(move || receive(&listener));

    let fake = Arc::new(Fake::default());
    *fake.windows.lock().unwrap() = vec![
        window(0xa1, "Editor", "DP-1"),
        window(0xb2, "Terminal", "HEADLESS-1"),
    ];
    let desk = Desk::start("test", Box::new(Arc::clone(&fake)));
    let mut args = Args::parse_from(["test", "--once"]).link;
    args.windows = Some(Arc::clone(&desk));
    let me = Identity::generate().unwrap();
    let mut trust = TrustStore::in_memory();
    let mut pairing = TerminalPairing {
        preset: Some(CODE.into()),
    };
    let stream = TcpStream::connect(addr).unwrap();
    let link =
        secure::establish(stream, Side::Sender, &me, &mut trust, &mut pairing, "pc").unwrap();
    let wake: crate::Waker = Arc::new(|| {});
    let receiver = ConnectedReceiver::greet(link, "test", "a test", &args, &wake, None).unwrap();
    // Only once the receiver's own `Features` came, after its greeting.
    assert!(!receiver.takes_windows());
    let mut receiver = receiver;
    receiver.extends = true;

    let latest = Arc::new(Latest::default());
    let bytes = [0x40u8; 16 * 16 * 4];
    latest.record_with((16, 16), Instant::now(), |screen, rows| {
        screen::pixels::update(&bytes, (16, 0, 0), screen, rows, screen::pixels::bgra)
    });
    let screen = Screen {
        input: Nowhere,
        latest: Arc::clone(&latest),
        windows: Some(Here {
            desk,
            monitor: Arc::new(|| Some("HEADLESS-1".into())),
        }),
    };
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
    let (arrivals, arrived) = mpsc::channel();
    let (left, _) = mpsc::channel();
    arrivals.send(receiver).unwrap();
    let served = thread::spawn(move || screen::serve(screen, arrived, left, serving));

    let (screens, lists) = tablet.join().unwrap();
    assert_eq!(
        screens,
        [
            ("DP-1 screen".into(), false),
            ("HEADLESS-1 screen".into(), true)
        ]
    );
    assert!(lists >= 2, "the list after the move came too");
    assert_eq!(*fake.moved.lock().unwrap(), [(0xa1, "HEADLESS-1".into())]);
    drop(arrivals);
    latest.wake();
    served.join().unwrap().unwrap();
}
