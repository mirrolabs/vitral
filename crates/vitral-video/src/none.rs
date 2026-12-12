// SPDX-License-Identifier: AGPL-3.0-only
//! Systems without a supported video framework: no encoder, no decoder.

use vitral_proto::Codec;

use crate::{Acceleration, ActiveTiles, Chroma, CodedFrame, Decoding, EncoderConfig, VideoError};

/// An encoder for one video layer; none can be made on this system.
pub struct Encoder {
    config: EncoderConfig,
}

impl Encoder {
    pub fn hardware_names() -> Vec<String> {
        Vec::new()
    }

    pub fn broken_names() -> Vec<String> {
        Vec::new()
    }

    pub fn available(_codec: Codec, _acceleration: Acceleration) -> bool {
        false
    }

    pub fn available_444(_codec: Codec) -> bool {
        false
    }

    pub fn new(config: EncoderConfig) -> Result<Self, VideoError> {
        Err(VideoError::Unavailable(config.codec))
    }

    /// Sets the bit rate of the running encoder; not taken here: a new
    /// encoder is made instead.
    pub fn set_bitrate(&mut self, _bitrate: u32) -> Result<(), VideoError> {
        Err(VideoError::Codec(
            "the bit rate is set when the encoder starts".into(),
        ))
    }

    /// How long the last picture took to convert and to code, where the
    /// encoder says it.
    pub fn split(&self) -> Option<(std::time::Duration, std::time::Duration)> {
        None
    }

    pub fn element(&self) -> &str {
        "none"
    }

    pub fn config(&self) -> &EncoderConfig {
        &self.config
    }

    pub fn chroma(&self) -> Chroma {
        Chroma::Yuv420
    }

    pub fn encode(
        &mut self,
        _pixels: &[u32],
        _keyframe: bool,
    ) -> Result<Vec<CodedFrame>, VideoError> {
        Err(VideoError::Unavailable(self.config.codec))
    }

    pub fn encode_masked(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
        _active: Option<ActiveTiles<'_>>,
    ) -> Result<Vec<CodedFrame>, VideoError> {
        self.encode(pixels, keyframe)
    }
}

/// A decoder for one video layer; none can be made on this system.
pub struct Decoder;

impl Decoder {
    pub fn available(_codec: Codec) -> bool {
        false
    }

    pub fn decoding(_codec: Codec) -> Option<Decoding> {
        None
    }

    pub fn new(
        codec: Codec,
        _chroma: Chroma,
        _width: u32,
        _height: u32,
    ) -> Result<Self, VideoError> {
        Err(VideoError::Unavailable(codec))
    }

    pub fn element(&self) -> &str {
        "none"
    }

    pub fn decode(&mut self, _keyframe: bool, _data: &[u8]) -> Result<Option<&[u32]>, VideoError> {
        Ok(None)
    }

    pub fn poll(&mut self) -> Result<Option<&[u32]>, VideoError> {
        Ok(None)
    }
}
