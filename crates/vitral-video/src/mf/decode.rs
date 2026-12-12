// SPDX-License-Identifier: AGPL-3.0-only
//! Decoding through Media Foundation (`vitral-win32`), for the native
//! receiver.
//!
//! One system decoder per video layer: of those that work synchronously,
//! the first the system ranks that takes the stream and gives NV12;
//! Windows' own for H.264, those of its extensions for HEVC, AV1 and VP9
//! where installed. They decode on the processor. The NV12 pictures, at the
//! coded size, become XRGB8888 at the layer's size here (BT.709, limited
//! range, as the senders code them). They decode 4:2:0 streams only: a
//! 4:4:4 layer is never offered (`docs/video-444.md`).

use vitral_proto::{Chroma, Codec};
use vitral_win32::decoded;
use vitral_win32::video::decode::{self, Coding};

use crate::{Decoding, VideoError};

/// What Media Foundation calls `codec`'s stream.
fn coding(codec: Codec) -> Coding {
    match codec {
        Codec::H264 => Coding::H264,
        Codec::Hevc => Coding::Hevc,
        Codec::Av1 => Coding::Av1,
        Codec::Vp9 => Coding::Vp9,
    }
}

/// A decoder for one video layer.
pub struct Decoder {
    decoder: decode::Decoder,
    width: u32,
    height: u32,
    /// The newest picture, XRGB8888 at the layer's size.
    picture: Vec<u32>,
}

impl Decoder {
    /// True if this system decodes `codec`: a Media Foundation decoder of
    /// it starts and gives NV12. Tried once for each codec, then remembered.
    pub fn available(codec: Codec) -> bool {
        decode::available(coding(codec))
    }

    /// How this system decodes `codec`, if it does: on the processor, in
    /// 4:2:0.
    pub fn decoding(codec: Codec) -> Option<Decoding> {
        Self::available(codec).then_some(Decoding {
            hardware: false,
            yuv444: false,
        })
    }

    /// Starts a decoder for a layer of `codec`, `width` by `height`, in
    /// 4:2:0 only.
    pub fn new(codec: Codec, chroma: Chroma, width: u32, height: u32) -> Result<Self, VideoError> {
        if width == 0 || height == 0 {
            return Err(VideoError::InvalidSize);
        }
        if chroma == Chroma::Yuv444 || !Self::available(codec) {
            return Err(VideoError::Unavailable(codec));
        }
        let decoder =
            decode::Decoder::new(coding(codec), width, height).map_err(VideoError::Codec)?;
        // Which decoder decodes the video, once for each.
        static NAMED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        if let Ok(mut named) = NAMED.lock() {
            if !named.iter().any(|n| n == decoder.name()) {
                named.push(decoder.name().to_owned());
                eprintln!(
                    "vitral-video: {codec:?} pictures of {width}x{height} are decoded by {}",
                    decoder.name()
                );
            }
        }
        Ok(Self {
            decoder,
            width,
            height,
            picture: Vec::new(),
        })
    }

    /// The system decoder in use, for logs.
    pub fn element(&self) -> &str {
        self.decoder.name()
    }

    /// Gives the decoder one coded picture; returns the newest decoded
    /// picture that came out, if any, XRGB8888 at the layer's size: the
    /// coded picture's top left part, black where it is smaller. A decoder
    /// may give a picture one or two coded pictures late; the last ones
    /// come with the next calls.
    pub fn decode(&mut self, keyframe: bool, data: &[u8]) -> Result<Option<&[u32]>, VideoError> {
        let Some(frame) = self
            .decoder
            .decode(data, keyframe)
            .map_err(VideoError::Codec)?
        else {
            return Ok(None);
        };
        let (width, height) = (self.width as usize, self.height as usize);
        if !decoded::to_xrgb(&frame, width, height, &mut self.picture) {
            return Err(VideoError::WrongPictureSize);
        }
        Ok(Some(&self.picture))
    }

    /// The newest picture decoded since the last call: none, as a
    /// synchronous decoder gives its pictures as it is given frames.
    pub fn poll(&mut self) -> Result<Option<&[u32]>, VideoError> {
        Ok(None)
    }
}
