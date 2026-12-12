// SPDX-License-Identifier: AGPL-3.0-only
//! Browsers greeted apart: one that never greets holds up no other, and is
//! let go once [`crate::GREETING_WITHIN`] has passed.

use std::net::{TcpListener, TcpStream};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use vitral_proto::caps;
use vitral_receiver_core::{Limits, Receiver};
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{self, SecureLink, Side, TerminalPairing};
use vitral_transport::MessageWriter;

use super::Greeting;
use crate::LinkArgs;

const CODE: &str = "271828";

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    link: LinkArgs,
}

fn pairing() -> TerminalPairing {
    TerminalPairing {
        preset: Some(CODE.into()),
    }
}

/// A browser's secure link to `listener`: it greets the sender if
/// `greets`, else says nothing, until `done` says the test is over.
fn browser(listener: &TcpListener, greets: bool, done: mpsc::Receiver<()>) {
    let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    thread::spawn(move || {
        let me = Identity::generate().unwrap();
        let mut trust = TrustStore::in_memory();
        let link = secure::establish(
            stream,
            Side::Receiver,
            &me,
            &mut trust,
            &mut pairing(),
            "phone",
        )
        .unwrap();
        let mut writer = link.writer;
        if greets {
            let receiver = Receiver::with_caps(Limits::default(), caps::ALL & !caps::VIDEO);
            writer.send(&receiver.hello()).unwrap();
            writer.flush().unwrap();
        }
        let _ = done.recv();
    });
}

/// The sender's end of the next link to `listener`.
fn accepted(listener: &TcpListener, identity: &Identity) -> SecureLink {
    let (stream, _) = listener.accept().unwrap();
    let mut trust = TrustStore::in_memory();
    secure::establish(
        stream,
        Side::Sender,
        identity,
        &mut trust,
        &mut pairing(),
        "computer",
    )
    .unwrap()
}

#[test]
fn a_browser_that_does_not_greet_holds_up_no_other() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let me = Identity::generate().unwrap();
    let (found, arrived) = mpsc::channel();
    let greeting = Greeting {
        program: "test",
        to: "a test".into(),
        args: Args::parse_from(["test"]).link,
        wake: Arc::new(|| {}),
        audio: None,
        disabled: Arc::default(),
    };
    let (silent_done, silent_wait) = mpsc::channel();
    let (greets_done, greets_wait) = mpsc::channel();
    // The first never greets, as a page that went away, or stopped.
    browser(&listener, false, silent_wait);
    greeting.greet_apart(accepted(&listener, &me), &found);
    let started = Instant::now();
    browser(&listener, true, greets_wait);
    greeting.greet_apart(accepted(&listener, &me), &found);
    let receiver = arrived
        .recv_timeout(Duration::from_secs(5))
        .expect("the second browser is greeted")
        .expect("greeted");
    assert!(
        started.elapsed() < crate::GREETING_WITHIN,
        "the second waited for the first: {:?}",
        started.elapsed()
    );
    assert_eq!(receiver.name, "phone");
    // The first is let go once its time is up, and never arrives.
    assert!(arrived.recv_timeout(crate::GREETING_WITHIN * 2).is_err());
    drop((silent_done, greets_done));
}
