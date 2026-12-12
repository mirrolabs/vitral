// SPDX-License-Identifier: AGPL-3.0-only
//! A sender and a receiver in one process, joined by in-memory links.
//!
//! The engine draws one frame of a 64 × 48 output, the receiver composes it,
//! acknowledges it, and the program checks that the receiver shows exactly
//! the pixels the sender drew. Run it with:
//!
//! ```sh
//! cargo run -p vitral-engine --example loopback
//! ```
//!
//! A real sender replaces `memory::pair` with a secure link
//! (`vitral_transport::secure`) and runs each half of the link on its own
//! thread; the calls on the engine and the receiver stay the same.

use std::error::Error;

use vitral_engine::{Engine, EngineConfig, Placement};
use vitral_proto::{Message, Rect};
use vitral_receiver_core::{Event, Receiver};
use vitral_transport::memory::{self, MemoryReader};
use vitral_transport::{MessageReader, MessageWriter};

/// Output size in pixels.
const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
/// The output and the one layer that covers it.
const OUTPUT: u16 = 0;
const LAYER: u32 = 1;

fn main() -> Result<(), Box<dyn Error>> {
    // A link is one-way, so a session uses two: sender to receiver, and
    // receiver to sender for the greeting and acknowledgements.
    let (mut to_receiver, mut from_sender) = memory::pair();
    let (mut to_sender, mut from_receiver) = memory::pair();

    let mut engine = Engine::new(EngineConfig::default());
    let mut receiver = Receiver::default();

    // 1. Handshake: each peer sends its `Hello` and accepts the other's.
    //    Both then use only the features both announced.
    to_receiver.send(&engine.hello())?;
    to_sender.send(&receiver.hello())?;
    let hello = from_receiver
        .recv()?
        .ok_or("the receiver closed the link")?;
    let caps = engine.accept_hello(&hello)?;
    deliver(&mut from_sender, &mut receiver, &mut to_sender)?;
    println!("negotiated features: {caps:#010x}");

    // 2. The sender describes its screen: one output, one layer over all of
    //    it, and that layer's pixels (XRGB8888, row-major).
    let pixels: Vec<u32> = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x * 4) << 16 | (y * 5) << 8 | 0x80))
        .collect();
    engine.add_output(OUTPUT, WIDTH, HEIGHT, 60_000)?;
    engine.create_layer(LAYER, OUTPUT, WIDTH, HEIGHT)?;
    engine.place_layer(
        LAYER,
        Placement {
            x: 0,
            y: 0,
            z: 0,
            visible: true,
        },
    )?;
    let _sent = engine.update_layer(LAYER, Rect::new(0, 0, WIDTH, HEIGHT), &pixels)?;

    // 3. `commit` closes the frame and returns the messages it needs.
    let mut bytes = 0;
    for msg in engine.commit(OUTPUT, 0)? {
        bytes += to_receiver.send(&msg)?;
    }
    to_receiver.flush()?;
    println!("frame sent: {bytes} bytes for {} pixels", pixels.len());

    // 4. The receiver applies the frame and acknowledges it; the engine
    //    takes the acknowledgement for flow control.
    deliver(&mut from_sender, &mut receiver, &mut to_sender)?;
    while let Some(Message::Ack {
        output,
        seq,
        sent_us: _,
    }) = from_receiver.try_recv()?
    {
        engine.acknowledge(output, seq)?;
    }
    assert_eq!(engine.unacknowledged(OUTPUT), 0);

    // 5. The receiver's composed picture is the sender's, pixel for pixel.
    let mut shown = Vec::new();
    let size = receiver.present(OUTPUT, &mut shown);
    assert_eq!(size, Some((WIDTH, HEIGHT)));
    assert_eq!(shown, pixels);
    println!("the receiver shows the sender's {WIDTH}x{HEIGHT} picture");

    to_receiver.close()?;
    to_sender.close()?;
    Ok(())
}

/// Applies every message waiting on `link` to `receiver`, and answers each
/// completed frame with a `Message::Ack` on `reply`.
fn deliver(
    link: &mut MemoryReader,
    receiver: &mut Receiver,
    reply: &mut impl MessageWriter,
) -> Result<(), Box<dyn Error>> {
    while let Some(msg) = link.try_recv()? {
        if let Some(Event::Frame {
            output,
            seq,
            sent_us,
        }) = receiver.handle(msg)?
        {
            let _bytes = reply.send(&Message::Ack {
                output,
                seq,
                sent_us,
            })?;
        }
    }
    Ok(())
}
