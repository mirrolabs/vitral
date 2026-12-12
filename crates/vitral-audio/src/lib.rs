// SPDX-License-Identifier: AGPL-3.0-only
//! The computer's sound, recorded and encoded as Opus for Vitral's audio stream.
//!
//! Senders use this crate through `vitral-sender`. The stream is specified in
//! spec §5.18 and described in `docs/audio.md`. Sound goes through four stages:
//!
//! 1. [`capture`] records what the system plays: the monitor of the default
//!    output through GStreamer on Linux, the WASAPI loopback on Windows.
//! 2. [`frames`] cuts it into frames of 10 ms ([`FRAME_US`]).
//! 3. [`encoder`] encodes each frame as one Opus packet.
//! 4. [`hub`] sends each packet to the one receiver that plays it, as soon as
//!    the packet is encoded. [`route`] chooses that receiver: the device that
//!    asked for sound last, unless its sound is switched off ([`switch`]).

use std::error::Error;

use vitral_proto::{AudioCodec, Message};

pub mod capture;
pub mod encoder;
pub mod frames;
pub mod hub;
pub mod route;

pub use capture::Source;
pub use hub::{Hub, Sink};
pub use route::switch;

/// Samples a second, a channel.
pub const RATE: u32 = 48_000;
/// Channels: stereo.
pub const CHANNELS: usize = 2;
/// The sound of one packet, in microseconds.
pub const FRAME_US: u32 = 10_000;
/// Samples of one packet, a channel.
pub const FRAME: usize = (RATE as usize) * (FRAME_US as usize) / 1_000_000;
/// The mean bit rate the encoder aims at, in bits a second: near
/// transparent for most music at this frame length (`docs/audio.md`).
pub const BITRATE: i32 = 112_000;

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// The message that starts the stream for a receiver.
pub fn start_message() -> Message {
    Message::AudioStart {
        codec: AudioCodec::Opus,
        channels: CHANNELS as u8,
        frame_us: FRAME_US,
        key: None,
    }
}

#[cfg(test)]
mod tests;
