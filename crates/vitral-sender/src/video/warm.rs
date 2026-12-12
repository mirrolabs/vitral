// SPDX-License-Identifier: AGPL-3.0-only
//! Encoders that have coded a picture before their layer needs them.
//!
//! The first picture an encoder codes takes far longer than the next while
//! it sets itself up: 350 ms against 16 on a PC's GPU, which held the first
//! picture of a video area and everything sent after it. Coded in the thread
//! that starts the encoder ([`super::ReceiverVideo::follow`]), a black
//! picture takes that time off the layer's first picture. Nothing of it
//! reaches the receiver: a layer's first picture is a key frame.

use vitral_video::{Encoder, EncoderConfig, VideoError};

/// An encoder for `config` that has coded one picture. One that kept that
/// picture back, which it would then hand over with the layer's first, is
/// left for a new one, not warmed.
pub(super) fn started(config: EncoderConfig) -> Result<Encoder, VideoError> {
    let mut encoder = Encoder::new(config)?;
    let black = vec![0u32; config.width as usize * config.height as usize];
    match encoder.encode(&black, true) {
        Ok(coded) if !coded.is_empty() => Ok(encoder),
        _ => Encoder::new(config),
    }
}
