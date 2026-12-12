// SPDX-License-Identifier: AGPL-3.0-only
//! The video codecs a native receiver offers, from how its system decodes
//! each ([`Decoding`]).
//!
//! A link takes the codec both sides have that spends the fewest bits (AV1,
//! HEVC, VP9, then H.264), whoever decodes it. So, as senders do with their
//! encoders, a receiver offers the codecs it decodes in hardware where there
//! are any, and those of the processor only where there are none: a board
//! that decodes HEVC in hardware and AV1 only on its processor, such as a
//! Raspberry Pi 5, offers HEVC alone, and is never sent AV1 that its
//! processor would struggle with. A codec's 4:4:4 bit goes only with its
//! own, and only where its hardware decoder decodes 4:4:4 too.

use vitral_proto::{caps, Codec};

use crate::Decoder;

/// How this system decodes a codec: with the decoder a layer of it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decoding {
    /// It decodes on a GPU or a video engine, not on the processor.
    pub hardware: bool,
    /// It also decodes the codec's 4:4:4 streams, in hardware.
    pub yuv444: bool,
}

/// The capability bits of the codecs this system decodes, for a native
/// receiver's `Hello`: those decoded in hardware where any is, else those
/// of the processor, with 4:4:4 where the hardware decodes it.
pub fn decoder_caps() -> u32 {
    offer(
        Codec::PREFERENCE
            .into_iter()
            .map(|codec| (codec, Decoder::decoding(codec))),
    )
}

/// The capability bits to offer for how each codec is decoded, if it is:
/// those decoded in hardware where any is, else those of the processor;
/// 4:4:4 where the hardware decoder of an offered codec decodes it.
pub(crate) fn offer(decodings: impl IntoIterator<Item = (Codec, Option<Decoding>)>) -> u32 {
    let found: Vec<(Codec, Decoding)> = decodings
        .into_iter()
        .filter_map(|(codec, d)| d.map(|d| (codec, d)))
        .collect();
    let any_hardware = found.iter().any(|(_, d)| d.hardware);
    found
        .iter()
        .filter(|(_, d)| d.hardware || !any_hardware)
        .fold(0, |bits, &(codec, d)| {
            let yuv444 = if d.hardware && d.yuv444 {
                codec.cap_444()
            } else {
                0
            };
            bits | codec.cap() | yuv444
        })
        & caps::VIDEO
}

#[cfg(test)]
mod tests {
    use super::*;

    const HARDWARE: Option<Decoding> = Some(Decoding {
        hardware: true,
        yuv444: false,
    });
    const HARDWARE_444: Option<Decoding> = Some(Decoding {
        hardware: true,
        yuv444: true,
    });
    const SOFTWARE: Option<Decoding> = Some(Decoding {
        hardware: false,
        yuv444: false,
    });

    fn offered(av1: Option<Decoding>, vp9: Option<Decoding>, h264: Option<Decoding>) -> u32 {
        offer([(Codec::Av1, av1), (Codec::Vp9, vp9), (Codec::H264, h264)])
    }

    #[test]
    fn the_processors_codecs_are_offered_only_without_hardware_ones() {
        assert_eq!(offered(None, None, None), 0);
        // Every decoder on the processor: all of them.
        assert_eq!(
            offered(SOFTWARE, SOFTWARE, SOFTWARE),
            caps::VIDEO_AV1 | caps::VIDEO_VP9 | caps::VIDEO_H264
        );
        // One in hardware: that one only.
        assert_eq!(offered(SOFTWARE, None, HARDWARE), caps::VIDEO_H264);
    }

    #[test]
    fn a_raspberry_pi_offers_what_its_video_engine_decodes() {
        // Pi 5: HEVC in hardware; AV1, VP9 and H.264 on the processor.
        let pi5 = [
            (Codec::Av1, SOFTWARE),
            (Codec::Hevc, HARDWARE),
            (Codec::Vp9, SOFTWARE),
            (Codec::H264, SOFTWARE),
        ];
        assert_eq!(offer(pi5), caps::VIDEO_HEVC);
        // Pi 4: HEVC and H.264 in hardware.
        let pi4 = [
            (Codec::Av1, SOFTWARE),
            (Codec::Hevc, HARDWARE),
            (Codec::Vp9, SOFTWARE),
            (Codec::H264, HARDWARE),
        ];
        assert_eq!(offer(pi4), caps::VIDEO_HEVC | caps::VIDEO_H264);
        // A board whose HEVC decoder does not work (its pictures cannot be
        // converted): every codec on the processor.
        let pi5_without_engine = [(Codec::Av1, SOFTWARE), (Codec::Hevc, SOFTWARE)];
        assert_eq!(
            offer(pi5_without_engine),
            caps::VIDEO_AV1 | caps::VIDEO_HEVC
        );
    }

    #[test]
    fn yuv444_only_from_hardware_and_with_its_codec() {
        assert_eq!(
            offer([(Codec::Hevc, HARDWARE_444), (Codec::Av1, HARDWARE)]),
            caps::VIDEO_HEVC | caps::VIDEO_HEVC_444 | caps::VIDEO_AV1
        );
        // The processor never decodes 4:4:4, even if said to.
        let software_444 = Some(Decoding {
            hardware: false,
            yuv444: true,
        });
        assert_eq!(offer([(Codec::Av1, software_444)]), caps::VIDEO_AV1);
        // VP9 and H.264 have no 4:4:4 bit.
        assert_eq!(
            offer([(Codec::Vp9, HARDWARE_444), (Codec::H264, HARDWARE_444)]),
            caps::VIDEO_VP9 | caps::VIDEO_H264
        );
    }
}
