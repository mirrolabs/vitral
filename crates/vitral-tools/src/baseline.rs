// SPDX-License-Identifier: AGPL-3.0-only
//! Flat-framebuffer baseline.
//!
//! This is how single-surface USB and network displays usually work: the
//! whole screen is composed on the sender into one picture, the changed area
//! is found by comparison with the previous picture, and that area is
//! compressed and sent. It uses the very same engine and codec as Vitral,
//! restricted to one full-screen layer, so the comparison isolates the effect
//! of sending layers instead of a flat picture.

use vitral_engine::{Engine, EngineConfig, EngineError, Placement};
use vitral_proto::{caps, Message, Rect};

use crate::driver::OUTPUT;
use crate::scene::{cursor_image, Scene};

const SCREEN: u32 = 1;

pub struct FlatDriver {
    engine: Engine,
    started: bool,
}

impl FlatDriver {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            engine: Engine::new(config),
            started: false,
        }
    }

    pub fn hello(&self) -> Message {
        self.engine.hello()
    }

    /// Accepts the receiver's greeting; returns the negotiated features.
    ///
    /// The baseline is a plain flat display: it sends the changed area of the
    /// picture and does not use in-layer copies, so it does not detect
    /// scrolling either.
    pub fn accept_hello(&mut self, msg: &Message) -> Result<u32, EngineError> {
        let plain = match msg {
            Message::Hello {
                version,
                role,
                caps: offered,
            } => Message::Hello {
                version: *version,
                role: *role,
                caps: offered & !caps::LAYER_COPY,
            },
            other => other.clone(),
        };
        self.engine.accept_hello(&plain)
    }

    /// Produces the messages for the current state of `scene`. The cursor is
    /// still sent on its own, so only the layering differs from Vitral.
    pub fn frame(&mut self, scene: &Scene, sent_us: u64) -> Result<Vec<Message>, EngineError> {
        let e = &mut self.engine;
        if !self.started {
            self.started = true;
            e.add_output(OUTPUT, scene.width, scene.height, 60_000)?;
            let (cw, ch, cursor) = cursor_image();
            e.set_cursor_image(cw, ch, 0, 0, &cursor)?;
            e.create_layer(SCREEN, OUTPUT, scene.width, scene.height)?;
            e.place_layer(
                SCREEN,
                Placement {
                    x: 0,
                    y: 0,
                    z: 0,
                    visible: true,
                },
            )?;
        }
        let picture = scene.compose();
        e.update_layer(SCREEN, Rect::new(0, 0, scene.width, scene.height), &picture)?;
        e.move_cursor(OUTPUT, scene.cursor.0, scene.cursor.1, true)?;
        e.commit(OUTPUT, sent_us)
    }
}
