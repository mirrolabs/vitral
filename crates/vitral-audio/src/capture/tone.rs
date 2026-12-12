// SPDX-License-Identifier: AGPL-3.0-only
//! A tone made here ([`Tone`]), handed over in pieces of 10 ms at the pace
//! of the clock, as a sound card would: for tests, and to try the audio
//! stream on a computer that plays nothing.

use std::f32::consts::TAU;
use std::thread;
use std::time::{Duration, Instant};

use super::Capture;
use crate::frames::Chunk;
use crate::{Result, CHANNELS, FRAME, FRAME_US, RATE};

/// The loudness of the tone: a quarter of full scale.
const LEVEL: f32 = 0.25;

/// A sine tone, the same in both channels.
pub struct Tone {
    hz: f32,
    /// Samples made so far, a channel.
    made: u64,
    start: Instant,
}

impl Tone {
    pub fn new(hz: f32) -> Self {
        Self {
            hz,
            made: 0,
            start: Instant::now(),
        }
    }

    /// The next `frames` samples a channel, interleaved.
    pub fn samples(&mut self, frames: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames * CHANNELS);
        for i in 0..frames as u64 {
            let t = (self.made + i) as f64 / f64::from(RATE);
            let phase = (f64::from(self.hz) * t).fract() as f32;
            let v = LEVEL * (TAU * phase).sin();
            out.extend(std::iter::repeat_n(v, CHANNELS));
        }
        self.made += frames as u64;
        out
    }
}

impl Capture for Tone {
    fn next(&mut self) -> Result<Option<Chunk>> {
        let at = self.start + Duration::from_micros(self.made * 1_000_000 / u64::from(RATE));
        // Handed over once its last sample is due, as recorded sound is.
        let due = at + Duration::from_micros(u64::from(FRAME_US));
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            thread::sleep(wait);
        }
        Ok(Some(Chunk {
            samples: self.samples(FRAME),
            at,
            discontinuity: false,
        }))
    }

    fn name(&self) -> String {
        format!("a tone of {} Hz", self.hz)
    }
}
