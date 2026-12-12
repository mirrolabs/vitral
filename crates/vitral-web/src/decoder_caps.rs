// SPDX-License-Identifier: AGPL-3.0-only
//! The capability bits of what the browser's decoders said
//! (`probeCodecs` in `www/decoders.js`): bit n for protocol codec n, bit 8 + n
//! for that codec in 4:4:4, decoded in hardware.

use vitral_proto::Codec;

/// The capability bits the page offers for the bits `probeCodecs` gave. A
/// 4:4:4 bit counts only with its codec's own bit, and only for codecs that
/// have a 4:4:4 variant.
pub fn caps(bits: u32) -> u32 {
    Codec::PREFERENCE
        .into_iter()
        .filter(|&codec| bits & (1 << codec as u8) != 0)
        .fold(0, |caps, codec| {
            let yuv444 = bits & (1 << (8 + codec as u8)) != 0;
            caps | codec.cap() | if yuv444 { codec.cap_444() } else { 0 }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vitral_proto::caps;

    #[test]
    fn yuv444_counts_only_with_its_codec() {
        assert_eq!(caps(0), 0);
        // AV1 (0) and HEVC (3), HEVC in 4:4:4 (8 + 3).
        assert_eq!(
            caps(1 | 1 << 3 | 1 << 11),
            caps::VIDEO_AV1 | caps::VIDEO_HEVC | caps::VIDEO_HEVC_444
        );
        // A 4:4:4 bit without its codec, or for VP9 and H.264, is dropped.
        assert_eq!(caps(1 << 8), 0);
        assert_eq!(
            caps(1 << 1 | 1 << 9 | 1 << 2 | 1 << 10),
            caps::VIDEO_VP9 | caps::VIDEO_H264
        );
        assert_eq!(caps(1 | 1 << 8), caps::VIDEO_AV1 | caps::VIDEO_AV1_444);
    }
}
