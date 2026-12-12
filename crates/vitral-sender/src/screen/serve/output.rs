// SPDX-License-Identifier: AGPL-3.0-only
//! The output a receiver is told about, and the layer of the screen on it.

use vitral_engine::Placement;

use super::{Connected, SCREEN_LAYER};
use crate::Result;

/// Tells a new receiver about the output and the screen layer; checks that
/// the monitor kept its size.
pub(super) fn start_output(c: &mut Connected, size: (u32, u32), sends_cursor: bool) -> Result<()> {
    let sends_input = c.receiver.sends_input() && sends_cursor;
    let (output, screen) = (c.receiver.output(), c.receiver.layer(SCREEN_LAYER));
    let engine = &mut c.receiver.engine;
    match c.size {
        None => {
            engine.add_output(output, size.0, size.1, 60_000)?;
            engine.create_layer(screen, output, size.0, size.1)?;
            engine.place_layer(
                screen,
                Placement {
                    x: 0,
                    y: 0,
                    z: 0,
                    visible: true,
                },
            )?;
            // The desktop's cursor is the one to see: a receiver whose pointer
            // drives the desktop hides its own, else shown next to it.
            if sends_input {
                engine.set_cursor_shape("none")?;
            }
            c.size = Some(size);
        }
        Some(known) if known != size => {
            engine.resize_output(output, size.0, size.1, 60_000)?;
            engine.destroy_layer(screen)?;
            engine.create_layer(screen, output, size.0, size.1)?;
            engine.place_layer(
                screen,
                Placement {
                    x: 0,
                    y: 0,
                    z: 0,
                    visible: true,
                },
            )?;
            c.video.stop(engine)?;
            c.size = Some(size);
        }
        Some(_) => {}
    }
    Ok(())
}
