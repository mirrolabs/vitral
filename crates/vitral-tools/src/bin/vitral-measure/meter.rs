// SPDX-License-Identifier: AGPL-3.0-only
//! The measurement: the sender's messages are counted as sent, and every
//! composed picture is fed to two flat-framebuffer engines to count what a
//! flat display would have sent.

use std::time::Instant;

use vitral_engine::{Engine, EngineConfig, Placement};
use vitral_proto::{caps, encode, Message, Rect};
use vitral_receiver_core::{Event, Limits, Receiver};
use vitral_transport::MessageReader;

use crate::{lock, send, Result, Session};

/// The last composed picture: pixels, width and height.
pub(crate) type Picture = (Vec<u32>, u32, u32);

/// Totals since the last `mark`.
#[derive(Default, Clone)]
pub(crate) struct Totals {
    pub(crate) frames: u64,
    pub(crate) layered: u64,
    pub(crate) flat: u64,
    pub(crate) flat_copy: u64,
    pub(crate) since: Option<Instant>,
}

/// Reads the sender's messages, acknowledges frames and counts bytes.
pub(crate) fn receive(
    reader: &mut impl MessageReader,
    session: &Session,
    keep_picture: bool,
) -> Result<()> {
    let mut meter = Meter {
        receiver: Receiver::new(Limits::default()),
        flat: Engine::new(EngineConfig::default()),
        flat_copy: Engine::new(EngineConfig::default()),
        layered: 0,
        session,
        keep_picture,
    };
    send(&session.writer, &[meter.receiver.hello()])?;
    while let Some(msg) = reader.recv()? {
        meter.layered += encode(&msg).len() as u64;
        match meter.receiver.handle(msg)? {
            Some(Event::Connected { caps: negotiated }) => meter.on_connected(negotiated)?,
            Some(Event::OutputConfigured {
                output,
                width,
                height,
                refresh_mhz,
            }) => meter.on_output(output, width, height, refresh_mhz)?,
            Some(Event::Frame {
                output,
                seq,
                sent_us,
            }) => meter.on_frame(output, seq, sent_us)?,
            Some(Event::CursorShape { name }) => {
                eprintln!("vitral-measure: the sender asked for the cursor \"{name}\"");
            }
            _ => {}
        }
    }
    Ok(())
}

/// The real receiver and the two flat displays it is compared with.
struct Meter<'a> {
    receiver: Receiver,
    /// A flat display that sends the changed area of the picture.
    flat: Engine,
    /// A flat display that also detects scrolling inside its one layer.
    flat_copy: Engine,
    /// Bytes the sender sent since the last frame.
    layered: u64,
    session: &'a Session,
    keep_picture: bool,
}

impl Meter<'_> {
    /// The flat displays get the same features as the real link.
    fn on_connected(&mut self, negotiated: u32) -> Result<()> {
        let plain = Receiver::with_caps(Limits::default(), negotiated & !caps::LAYER_COPY);
        self.flat.accept_hello(&plain.hello())?;
        let peer = Receiver::with_caps(Limits::default(), negotiated);
        self.flat_copy.accept_hello(&peer.hello())?;
        Ok(())
    }

    /// A flat display shows the output as one full-screen layer.
    fn on_output(&mut self, output: u16, width: u32, height: u32, refresh: u32) -> Result<()> {
        *lock(&self.session.output)? = output;
        for e in [&mut self.flat, &mut self.flat_copy] {
            e.add_output(output, width, height, refresh)?;
            e.create_layer(u32::from(output), output, width, height)?;
            e.place_layer(
                u32::from(output),
                Placement {
                    x: 0,
                    y: 0,
                    z: 0,
                    visible: true,
                },
            )?;
        }
        Ok(())
    }

    /// Acknowledges a frame and counts what each display sent for it.
    fn on_frame(&mut self, output: u16, seq: u64, sent_us: u64) -> Result<()> {
        let ack = Message::Ack {
            output,
            seq,
            sent_us,
        };
        send(&self.session.writer, &[ack])?;
        let Some(o) = self.receiver.output(output) else {
            return Ok(());
        };
        let (w, h) = (o.width, o.height);
        let mut sizes = [0u64; 2];
        for (e, size) in [&mut self.flat, &mut self.flat_copy]
            .into_iter()
            .zip(&mut sizes)
        {
            e.update_layer(u32::from(output), Rect::new(0, 0, w, h), &o.pixels)?;
            for m in e.commit(output, sent_us)? {
                if let Message::Commit { output, seq, .. } = m {
                    e.acknowledge(output, seq)?;
                }
                *size += encode(&m).len() as u64;
            }
        }
        if self.keep_picture {
            *lock(&self.session.picture)? = Some((o.pixels.clone(), w, h));
        }
        let mut t = lock(&self.session.totals)?;
        if t.since.is_some() {
            t.frames += 1;
            t.layered += self.layered;
            t.flat += sizes[0];
            t.flat_copy += sizes[1];
        }
        self.layered = 0;
        Ok(())
    }
}
