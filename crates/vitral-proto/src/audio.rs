// SPDX-License-Identifier: AGPL-3.0-only
//! Limits and codes of the audio messages (spec §5.18).

/// The longest data of a [`crate::Message::AudioPacket`], in bytes
/// (spec §5.18).
///
/// One Opus frame is at most 1 276 bytes: its TOC byte and 1 275 bytes of
/// payload (RFC 6716 §3.4, R2). The limit is 1 500, above that bound;
/// neither the specification nor the code records the reason for the
/// margin.
pub const MAX_AUDIO_PACKET: usize = 1500;
/// The size of an encoded [`crate::Message::AudioPacket`] before its data,
/// in bytes: type (1), `seq` (4), `captured_us` (8) and length (2).
pub const AUDIO_PACKET_HEADER: usize = 15;
/// The longest name of [`crate::Message::AudioOwner`], in bytes: the same
/// bound as the names devices give when they pair.
pub const MAX_AUDIO_NAME: usize = 64;

/// The states of [`crate::Message::AudioOwner`]: where the sound plays, as
/// seen by the receiver the message goes to.
pub mod audio_owner {
    /// The sound plays on another device, or on none.
    pub const ELSEWHERE: u8 = 0;
    /// The sound plays on this receiver.
    pub const HERE: u8 = 1;
    /// The sound is assigned to this receiver, which keeps it muted.
    pub const MUTED: u8 = 2;
    /// The sender's user switched sound off: it plays on no device.
    pub const OFF: u8 = 3;
    /// The highest state this version defines.
    pub const LAST: u8 = OFF;
}

/// Returns true if `name` may travel in [`crate::Message::AudioOwner`]: at
/// most [`MAX_AUDIO_NAME`] bytes without control characters. An empty name
/// means no device.
#[must_use]
pub fn valid_audio_name(name: &str) -> bool {
    name.len() <= MAX_AUDIO_NAME && !name.chars().any(char::is_control)
}

/// The durations an audio packet may hold, in microseconds: those an Opus
/// frame may have.
pub const AUDIO_FRAMES_US: [u32; 6] = [2500, 5000, 10_000, 20_000, 40_000, 60_000];
