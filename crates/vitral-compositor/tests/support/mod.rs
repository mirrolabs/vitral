// SPDX-License-Identifier: AGPL-3.0-only
//! The receiver side of the tests: a receiver that the compositor connects
//! to, input sent as that receiver, and waiting for pictures.

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::Message;
use vitral_receiver_core::{Event, Receiver};
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{self, SecureWriter, Side, TerminalPairing};
use vitral_transport::{MessageReader, MessageWriter};

pub(crate) mod client;

pub(crate) const SCREEN: (u32, u32) = (320, 240);
/// Pairing code used by both sides of the test.
pub(crate) const CODE: &str = "135790";
/// Where the compositor places its first window.
pub(crate) const ORIGIN: (u32, u32) = (48, 48);
pub(crate) const W: u32 = 64;
pub(crate) const H: u32 = 40;

/// The picture the receiver composed most recently.
pub(crate) type Shown = Arc<Mutex<Vec<u32>>>;
/// Lets the test send input as the receiver.
pub(crate) type Input = Arc<Mutex<Option<SecureWriter>>>;
/// Cursor names the receiver was asked to show, in order.
pub(crate) type Cursors = Arc<Mutex<Vec<String>>>;

/// Accepts the compositor's connection and plays the receiver.
pub(crate) fn start_receiver() -> (String, Shown, Input, Cursors) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (shown, input, cursors) = receive_once(listener);
    (addr, shown, input, cursors)
}

/// Accepts one connection on `listener` and plays the receiver for it.
pub(crate) fn receive_once(listener: TcpListener) -> (Shown, Input, Cursors) {
    let shown: Shown = Arc::default();
    let input: Input = Arc::default();
    let cursors: Cursors = Arc::default();
    let (out, writer_slot) = (Arc::clone(&shown), Arc::clone(&input));
    let cursor_names = Arc::clone(&cursors);
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let link = secure::establish(
            stream,
            Side::Receiver,
            &Identity::generate().unwrap(),
            &mut TrustStore::in_memory(),
            &mut TerminalPairing {
                preset: Some(CODE.into()),
            },
            "test receiver",
        )
        .unwrap();
        let mut reader = link.reader;
        let mut receiver = Receiver::default();
        {
            let mut writer = link.writer;
            writer.send(&receiver.hello()).unwrap();
            writer.flush().unwrap();
            *writer_slot.lock().unwrap() = Some(writer);
        }
        while let Ok(Some(msg)) = reader.recv() {
            let event = receiver.handle(msg).unwrap();
            if let Some(Event::CursorShape { name }) = event {
                cursor_names.lock().unwrap().push(name);
            } else if let Some(Event::Frame {
                output,
                seq,
                sent_us,
            }) = event
            {
                *out.lock().unwrap() = receiver.output(output).unwrap().pixels.clone();
                let ack = Message::Ack {
                    output,
                    seq,
                    sent_us,
                };
                let mut slot = writer_slot.lock().unwrap();
                let writer = slot.as_mut().unwrap();
                if writer.send(&ack).and_then(|_| writer.flush()).is_err() {
                    break;
                }
            }
        }
    });
    (shown, input, cursors)
}

pub(crate) fn send_input(input: &Input, msgs: &[Message]) {
    let mut slot = input.lock().unwrap();
    let writer = slot.as_mut().expect("the receiver is connected");
    for msg in msgs {
        writer.send(msg).unwrap();
    }
    writer.flush().unwrap();
}

/// Kills the compositor when the test ends, even if it fails.
pub(crate) struct Running(pub(crate) Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts the compositor and returns it with the path of its Wayland socket.
pub(crate) fn start_compositor(addr: &str, runtime: &Path) -> (Running, std::path::PathBuf) {
    let mut running = Running(
        Command::new(env!("CARGO_BIN_EXE_vitral-compositor"))
            .args(["--connect", addr])
            .args(["--width", &SCREEN.0.to_string()])
            .args(["--height", &SCREEN.1.to_string()])
            .args(["--pairing-code", CODE])
            .args(["--keyboard-layout", "us"])
            .arg("--identity-dir")
            .arg(runtime.join("identity"))
            .env("XDG_RUNTIME_DIR", runtime)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut stderr = BufReader::new(running.0.stderr.take().unwrap()).lines();
    for line in stderr.by_ref() {
        let line = line.unwrap();
        if let Some(name) = line.strip_prefix("vitral-compositor: WAYLAND_DISPLAY=") {
            // Keep showing what the compositor says, for failing tests.
            thread::spawn(move || stderr.for_each(|l| eprintln!("{}", l.unwrap_or_default())));
            return (running, runtime.join(name));
        }
    }
    panic!("the compositor did not open a socket");
}

/// Waits until the receiver shows `expected`, a `w` x `h` block, at (`x`, `y`).
pub(crate) fn wait_for_block(
    shown: &Shown,
    (x, y): (u32, u32),
    (w, h): (u32, u32),
    expected: &[u32],
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let picture = shown.lock().unwrap().clone();
        if picture.len() == (SCREEN.0 * SCREEN.1) as usize {
            let block: Vec<u32> = (0..h)
                .flat_map(|row| {
                    let start = ((y + row) * SCREEN.0 + x) as usize;
                    picture[start..start + w as usize].to_vec()
                })
                .collect();
            if block == expected {
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "the receiver never showed the expected pixels"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until the receiver shows `expected` at the window position.
pub(crate) fn wait_for(shown: &Shown, expected: &[u32]) {
    wait_for_block(shown, ORIGIN, (W, H), expected);
}
