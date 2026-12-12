// SPDX-License-Identifier: AGPL-3.0-only
//! The Opus encoder, set for this stream: 48 kHz stereo, frames of 10 ms,
//! constrained VBR around [`BITRATE`], DTX, and in-band FEC whose strength
//! follows the packets lost ([`Encoder::set_loss`]).

use opus::{Application, Bitrate, Channels, FrameSize};

use crate::{Result, BITRATE, CHANNELS, FRAME, RATE};

/// The most loss announced to the encoder, in percent. Above about 8 %
/// libopus codes music as speech (SILK) to carry FEC, which music loses
/// more by than the FEC gives back; speech is coded so already.
pub const MAX_LOSS_PERCENT: i32 = 5;
/// Room for one packet: a frame of Opus holds at most 1 275 bytes.
const MAX_PACKET: usize = 1276;

/// An Opus encoder for the stream.
pub struct Encoder {
    opus: opus::Encoder,
    packet: Vec<u8>,
    loss: i32,
}

impl Encoder {
    pub fn new() -> Result<Self> {
        // The general application, not the restricted low delay one: that
        // one saves 4 ms but codes neither SILK (speech, FEC) nor runs the
        // analysis that DTX needs to find silence in music.
        let mut opus = opus::Encoder::new(RATE, Channels::Stereo, Application::Audio)?;
        opus.set_bitrate(Bitrate::Bits(BITRATE))?;
        opus.set_vbr(true)?;
        opus.set_vbr_constraint(true)?;
        // The analysis of the signal (speech or music, activity) runs only
        // at the highest complexity; a 10 ms stereo frame then takes about
        // a tenth of a millisecond of one core.
        opus.set_complexity(10)?;
        opus.set_expert_frame_duration(FrameSize::Ms10)?;
        opus.set_dtx(true)?;
        opus.set_inband_fec(true)?;
        opus.set_packet_loss_perc(0)?;
        Ok(Self {
            opus,
            packet: vec![0; MAX_PACKET],
            loss: 0,
        })
    }

    /// Codes one frame: [`FRAME`] samples a channel, interleaved. A packet
    /// of 2 bytes or less carries no sound (DTX).
    pub fn encode(&mut self, frame: &[f32]) -> Result<&[u8]> {
        if frame.len() != FRAME * CHANNELS {
            return Err("an audio frame of the wrong length".into());
        }
        let len = self.opus.encode_float(frame, &mut self.packet)?;
        Ok(&self.packet[..len])
    }

    /// Tells the encoder the share of packets lost lately, in percent: its
    /// FEC grows with it. At 0 it adds none.
    pub fn set_loss(&mut self, percent: i32) -> Result<()> {
        let percent = percent.clamp(0, MAX_LOSS_PERCENT);
        if percent != self.loss {
            self.opus.set_packet_loss_perc(percent)?;
            self.loss = percent;
        }
        Ok(())
    }

    /// The loss the encoder was last told, in percent.
    pub fn loss(&self) -> i32 {
        self.loss
    }
}
