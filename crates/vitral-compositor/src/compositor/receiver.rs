// SPDX-License-Identifier: AGPL-3.0-only
//! The receiver: starting its screen, and serving it frame by frame. Links
//! to receivers, the greeting and input come from `vitral-sender`, as for
//! every sender.

use std::thread;
use std::time::{Duration, Instant};

use vitral_engine::{Engine, Placement};
use vitral_proto::Rect;
use vitral_sender::{ConnectedReceiver, Links};

use super::{App, Result, BACKGROUND, BACKGROUND_COLOR, OUTPUT};

/// Waits for the first receiver: the compositor starts only once one has
/// connected.
pub(super) fn first_receiver(links: &Links) -> Result<ConnectedReceiver> {
    loop {
        if let Some(receiver) = links.try_next()? {
            return Ok(receiver);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Starts the remote screen on a newly connected receiver: the output and the
/// desktop background, a solid layer sent once.
pub(super) fn start_output(engine: &mut Engine, state: &App, refresh: u32) -> Result<()> {
    engine.add_output(OUTPUT, state.width, state.height, refresh)?;
    engine.create_layer(BACKGROUND, OUTPUT, state.width, state.height)?;
    engine.update_layer(
        BACKGROUND,
        Rect::new(0, 0, state.width, state.height),
        &vec![BACKGROUND_COLOR; (state.width * state.height) as usize],
    )?;
    engine.place_layer(
        BACKGROUND,
        Placement {
            x: 0,
            y: 0,
            z: i16::MIN,
            visible: true,
        },
    )?;
    Ok(())
}

/// When the next frame is due, at a fixed rate.
pub(super) struct FrameClock {
    next: Instant,
    period: Duration,
}

impl FrameClock {
    pub(super) fn new(fps: u32) -> Self {
        Self {
            next: Instant::now(),
            period: Duration::from_secs_f64(1.0 / f64::from(fps.max(1))),
        }
    }

    /// The frames a second it is set to.
    pub(super) fn fps(&self) -> u32 {
        (1.0 / self.period.as_secs_f64()).round() as u32
    }

    /// True if a frame is due; then the next one is planned. After a long
    /// pause the clock starts again from now instead of catching up.
    fn due(&mut self) -> bool {
        let now = Instant::now();
        if now < self.next {
            return false;
        }
        self.next += self.period;
        if now > self.next + self.period {
            self.next = now + self.period;
        }
        true
    }
}

/// Handles what the receiver sent and, when a frame is due and flow control
/// lets it go, sends the changes. An error means the receiver is gone or
/// broke the protocol.
pub(super) fn serve_receiver(
    receiver: &mut ConnectedReceiver,
    state: &mut App,
    max_in_flight: u64,
    frames: &mut FrameClock,
    clock: Instant,
) -> Result<()> {
    receiver.pass_input(&mut |msg| state.handle_input(msg))?;
    if !frames.due() || !receiver.may_send(OUTPUT, max_in_flight, frames.fps()) {
        return Ok(());
    }
    state.stage_changes(&mut receiver.engine)?;
    // Nothing changed: no frame is sent at all.
    receiver.commit(OUTPUT, None)?;
    state.send_frame_callbacks(clock.elapsed().as_millis() as u32);
    Ok(())
}
