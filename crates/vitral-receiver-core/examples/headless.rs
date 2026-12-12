// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver without a window, for a program rather than a person: it waits
//! for a sender, composes its frames, writes the newest picture of each output
//! to a PPM file, and clicks once in the middle of the first picture.
//!
//! ```sh
//! cargo run -p vitral-receiver-core --example headless -- 127.0.0.1:7420 572031 /tmp/screen.ppm
//! # then, on the computer to show:
//! vitral-display --connect 127.0.0.1:7420 --pairing-code 572031
//! ```
//!
//! The pairing code is fixed here so that no one has to read it; a real
//! receiver shows a random one (the default of `Pairing::new_code`).

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::net::TcpListener;

use vitral_proto::{caps, Message};
use vitral_receiver_core::{Event, Limits, Receiver};
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{self, Pairing, Side};
use vitral_transport::{MessageReader, MessageWriter};

/// Left mouse button, as a Linux input event code.
const BTN_LEFT: u32 = 0x110;

/// Pairing with a code agreed in advance.
struct FixedCode(String);

impl Pairing for FixedCode {
    fn new_code(&mut self) -> io::Result<String> {
        Ok(self.0.clone())
    }
    fn show_code(&mut self, _code: &str) {}
    fn ask_code(&mut self) -> io::Result<String> {
        // Only a sender asks for a code.
        Err(io::Error::other("a receiver does not ask for a code"))
    }
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let address = args.next().unwrap_or_else(|| "127.0.0.1:7420".into());
    let code = args.next().unwrap_or_else(|| "572031".into());
    let path = args.next().unwrap_or_else(|| "screen.ppm".into());

    // A new identity and an empty trust store: the sender pairs every time.
    let identity = Identity::generate()?;
    let mut trust = TrustStore::in_memory();
    let (stream, _) = TcpListener::bind(&address)?.accept()?;
    let mut pairing = FixedCode(code);
    let link = secure::establish(
        stream,
        Side::Receiver,
        &identity,
        &mut trust,
        &mut pairing,
        "headless example",
    )?;
    let (mut writer, mut reader) = (link.writer, link.reader);
    eprintln!(
        "connected to {} ({})",
        link.peer.name, link.peer.fingerprint
    );

    // Announces no video codec: the sender sends exact tiles only.
    let mut receiver = Receiver::new(Limits::default());
    writer.send(&receiver.hello())?;
    writer.flush()?;

    let mut picture = Vec::new();
    let mut input = false;
    let mut clicked = false;
    while let Some(msg) = reader.recv()? {
        let event = match receiver.handle(msg) {
            Ok(event) => event,
            Err(e) => {
                eprintln!("protocol error, closing: {e}");
                break;
            }
        };
        match event {
            Some(Event::Connected { caps: negotiated }) => {
                input = negotiated & caps::INPUT != 0;
                // A sender that makes a screen for this device makes it this size.
                if negotiated & caps::SCREEN_SIZE != 0 {
                    writer.send(&Message::ScreenSize {
                        width: 1280,
                        height: 720,
                    })?;
                }
            }
            Some(Event::Frame {
                output,
                seq,
                sent_us,
            }) => {
                if let Some((width, height)) = receiver.present(output, &mut picture) {
                    write_ppm(&path, width, height, &picture)?;
                    if input && !clicked {
                        click(&mut writer, output, width as i32 / 2, height as i32 / 2)?;
                        clicked = true;
                    }
                }
                // Every frame is acknowledged: the sender paces itself on them.
                writer.send(&Message::Ack {
                    output,
                    seq,
                    sent_us,
                })?;
            }
            _ => {}
        }
        writer.flush()?;
    }
    Ok(())
}

/// Moves the pointer to (`x`, `y`) on `output` and clicks the left button.
fn click(writer: &mut impl MessageWriter, output: u16, x: i32, y: i32) -> io::Result<()> {
    writer.send(&Message::PointerMotion { output, x, y })?;
    for pressed in [true, false] {
        writer.send(&Message::PointerButton {
            button: BTN_LEFT,
            pressed,
        })?;
    }
    Ok(())
}

/// Writes XRGB8888 pixels as a binary PPM.
fn write_ppm(path: &str, width: u32, height: u32, pixels: &[u32]) -> io::Result<()> {
    let mut file = BufWriter::new(File::create(path)?);
    write!(file, "P6\n{width} {height}\n255\n")?;
    for p in pixels {
        file.write_all(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8])?;
    }
    file.flush()
}
