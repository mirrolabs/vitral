// SPDX-License-Identifier: AGPL-3.0-only
//! Codecs of video layers and of the audio stream, and how a link chooses
//! them.

use crate::{caps, DecodeError};

/// The codec of a video layer ([`crate::Message::VideoCreate`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// AV1.
    Av1 = 0,
    /// VP9.
    Vp9 = 1,
    /// H.264 (AVC).
    H264 = 2,
    /// HEVC (H.265).
    Hevc = 3,
}

impl Codec {
    /// Every codec, most preferred first: the one that needs the fewest bits
    /// for the same picture.
    pub const PREFERENCE: [Codec; 4] = [Codec::Av1, Codec::Hevc, Codec::Vp9, Codec::H264];

    /// The capability bit that announces this codec.
    pub const fn cap(self) -> u32 {
        match self {
            Codec::Av1 => caps::VIDEO_AV1,
            Codec::Vp9 => caps::VIDEO_VP9,
            Codec::H264 => caps::VIDEO_H264,
            Codec::Hevc => caps::VIDEO_HEVC,
        }
    }

    /// The capability bit that announces this codec in 4:4:4, or 0 for a
    /// codec without a 4:4:4 variant here (VP9, H.264).
    pub const fn cap_444(self) -> u32 {
        match self {
            Codec::Av1 => caps::VIDEO_AV1_444,
            Codec::Hevc => caps::VIDEO_HEVC_444,
            Codec::Vp9 | Codec::H264 => 0,
        }
    }

    /// The most preferred codec among the features `negotiated`, or `None`
    /// if no video codec was negotiated.
    ///
    /// The 4:4:4 bits play no part: they never make a link choose another
    /// codec.
    #[must_use]
    pub fn choose(negotiated: u32) -> Option<Codec> {
        Codec::PREFERENCE
            .into_iter()
            .find(|c| negotiated & c.cap() != 0)
    }
}

impl TryFrom<u8> for Codec {
    type Error = DecodeError;

    /// Reads the codec byte of [`crate::Message::VideoCreate`], with its
    /// 4:4:4 bit already cleared.
    fn try_from(byte: u8) -> Result<Self, DecodeError> {
        match byte {
            0 => Ok(Codec::Av1),
            1 => Ok(Codec::Vp9),
            2 => Ok(Codec::H264),
            3 => Ok(Codec::Hevc),
            _ => Err(DecodeError::Invalid("unknown video codec")),
        }
    }
}

/// The codec of an audio stream ([`crate::Message::AudioStart`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    /// Opus (RFC 6716) at 48 kHz: each packet is one Opus packet.
    Opus = 0,
}

impl AudioCodec {
    /// The capability bit that announces this codec.
    pub const fn cap(self) -> u32 {
        match self {
            AudioCodec::Opus => caps::AUDIO_OPUS,
        }
    }
}

impl TryFrom<u8> for AudioCodec {
    type Error = DecodeError;

    /// Reads the `codec` byte of [`crate::Message::AudioStart`].
    fn try_from(byte: u8) -> Result<Self, DecodeError> {
        match byte {
            0 => Ok(AudioCodec::Opus),
            _ => Err(DecodeError::Invalid("unknown audio codec")),
        }
    }
}

/// The chroma subsampling of a video layer's stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Chroma {
    /// 4:2:0: one colour sample per 2 by 2 pixels. Every receiver decodes
    /// it.
    #[default]
    Yuv420,
    /// 4:4:4: one colour sample per pixel, which keeps coloured text and
    /// thin lines sharp. Only where [`Codec::cap_444`] was negotiated.
    Yuv444,
}

impl Chroma {
    /// The chroma of `codec`'s layers on a link that negotiated
    /// `negotiated`: 4:4:4 only if both the codec and its 4:4:4 variant were
    /// negotiated.
    #[must_use]
    pub fn choose(codec: Codec, negotiated: u32) -> Chroma {
        let bits = codec.cap() | codec.cap_444();
        if codec.cap_444() != 0 && negotiated & bits == bits {
            Chroma::Yuv444
        } else {
            Chroma::Yuv420
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yuv444_needs_the_codec_and_its_variant() {
        let both = caps::VIDEO_HEVC | caps::VIDEO_HEVC_444;
        assert_eq!(Chroma::choose(Codec::Hevc, both), Chroma::Yuv444);
        assert_eq!(
            Chroma::choose(Codec::Hevc, caps::VIDEO_HEVC),
            Chroma::Yuv420
        );
        // A 4:4:4 bit alone, or another codec's, means nothing.
        assert_eq!(
            Chroma::choose(Codec::Hevc, caps::VIDEO_HEVC_444),
            Chroma::Yuv420
        );
        assert_eq!(Chroma::choose(Codec::Av1, both), Chroma::Yuv420);
        // VP9 and H.264 are never 4:4:4.
        assert_eq!(Chroma::choose(Codec::H264, caps::ALL), Chroma::Yuv420);
        assert_eq!(Chroma::choose(Codec::Vp9, caps::ALL), Chroma::Yuv420);
    }

    #[test]
    fn yuv444_never_changes_the_codec() {
        // AV1 in 4:2:0 stays preferred to HEVC in 4:4:4.
        let offered = caps::VIDEO_AV1 | caps::VIDEO_HEVC | caps::VIDEO_HEVC_444;
        assert_eq!(Codec::choose(offered), Some(Codec::Av1));
        assert_eq!(Codec::choose(caps::VIDEO_444), None);
    }

    #[test]
    fn each_codec_reads_back_from_its_byte() {
        for codec in Codec::PREFERENCE {
            assert_eq!(Codec::try_from(codec as u8), Ok(codec));
        }
        assert!(Codec::try_from(4).is_err());
        assert_eq!(AudioCodec::try_from(0), Ok(AudioCodec::Opus));
        assert!(AudioCodec::try_from(1).is_err());
    }
}
