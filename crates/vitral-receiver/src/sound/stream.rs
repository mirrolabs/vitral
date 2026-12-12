// SPDX-License-Identifier: AGPL-3.0-only
//! One audio stream of the sender (spec section 5.18): its packets decoded
//! with libopus in `seq` order through the adaptive buffer of
//! [`vitral_receiver_core::jitter`], and handed to the [`Player`].
//!
//! A packet the sender dropped is concealed before the next is decoded:
//! the last one missing from the forward error correction that the next
//! packet carries, where it carries any (speech and low rates), the others
//! by the decoder's packet loss concealment. A packet that has not come
//! when the player is about to run dry is concealed then
//! ([`Stream::deadline`]). A packet that fails to decode is concealed too.

use opus::{Channels, Decoder};
use vitral_receiver_core::jitter::{Jitter, NATIVE_LAG_MS};

use super::player::{Player, RATE};

/// The longest packet: 60 ms at 48 kHz, per channel.
const MAX_FRAME: usize = RATE as usize * 60 / 1000;

/// A stream being decoded.
pub struct Stream {
    decoder: Decoder,
    pub jitter: Jitter,
    channels: usize,
    /// Samples per channel of one packet.
    frame: usize,
    pcm: Vec<f32>,
}

impl Stream {
    /// A stream of `channels` channels (1 or 2) in packets of `frame_us`
    /// each, as `AudioStart` says (checked by the receiver core).
    pub fn new(channels: u8, frame_us: u32) -> Result<Self, String> {
        let layout = match channels {
            1 => Channels::Mono,
            2 => Channels::Stereo,
            n => return Err(format!("{n} audio channels")),
        };
        let decoder = Decoder::new(RATE, layout).map_err(|e| e.to_string())?;
        let frame = (u64::from(RATE) * u64::from(frame_us) / 1_000_000) as usize;
        if frame == 0 || frame > MAX_FRAME {
            return Err(format!("audio packets of {frame_us} µs"));
        }
        Ok(Self {
            decoder,
            jitter: Jitter::new(frame_us, NATIVE_LAG_MS),
            channels: usize::from(channels),
            frame,
            pcm: vec![0.0; MAX_FRAME * 2],
        })
    }

    /// Plays the packet `seq`, captured at `captured_us` on the sender's
    /// clock, arrived at `now_ms` on this side's.
    pub fn packet(
        &mut self,
        player: &mut Player,
        seq: u32,
        captured_us: u64,
        data: &[u8],
        now_ms: f64,
    ) {
        self.listen(player, now_ms);
        let plan = self.jitter.packet(seq, captured_us, data.len(), now_ms);
        for missing in 0..plan.conceal {
            // The last one missing may be in this packet's correction.
            let fec = (missing + 1 == plan.conceal && data.len() > 2).then_some(data);
            self.conceal(player, fec);
        }
        if plan.decode {
            self.decode(player, data);
        }
        player.set_target(self.jitter.target_ms(), self.jitter.silent());
    }

    /// In how many ms the next packet must be concealed if it has not come.
    pub fn due_in(&self, now_ms: f64) -> Option<f64> {
        self.jitter.due_in(now_ms)
    }

    /// Conceals the next packet if its time came and it has not.
    pub fn deadline(&mut self, player: &mut Player, now_ms: f64) {
        self.listen(player, now_ms);
        if self.jitter.deadline(now_ms) {
            self.conceal(player, None);
        }
        player.set_target(self.jitter.target_ms(), self.jitter.silent());
    }

    /// Tells the buffer what the player holds now.
    fn listen(&mut self, player: &mut Player, now_ms: f64) {
        let heard = player.heard();
        self.jitter
            .heard(heard.held_ms, heard.playing, heard.ran_dry, now_ms);
    }

    fn decode(&mut self, player: &mut Player, data: &[u8]) {
        let out = &mut self.pcm[..MAX_FRAME * self.channels];
        match self.decoder.decode_float(data, out, false) {
            Ok(samples) if samples > 0 => {
                player.push(&out[..samples * self.channels], self.channels);
            }
            // Not a protocol error: made up as if it never came.
            _ => self.conceal(player, None),
        }
    }

    /// Makes up one packet's sound: from `fec`, the next packet's
    /// correction, or by concealment (an empty packet to libopus).
    fn conceal(&mut self, player: &mut Player, fec: Option<&[u8]>) {
        let out = &mut self.pcm[..self.frame * self.channels];
        let made = match fec {
            Some(next) => self
                .decoder
                .decode_float(next, out, true)
                .or_else(|_| self.decoder.decode_float(&[], out, false)),
            None => self.decoder.decode_float(&[], out, false),
        };
        let samples = made.unwrap_or(0).min(self.frame);
        if samples == 0 {
            // A gap of silence rather than nothing, so the timing holds.
            out.fill(0.0);
            player.push(out, self.channels);
        } else {
            player.push(&out[..samples * self.channels], self.channels);
        }
    }
}
