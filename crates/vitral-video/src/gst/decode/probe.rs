// SPDX-License-Identifier: AGPL-3.0-only
//! The probe streams a decoder must decode before its codec is offered:
//! one key frame of each codec (`scripts/video-probes.sh`), of a picture of
//! four bands, red, green, blue and grey, 80 pixels wide each; in 4:2:0, and
//! in 4:4:4 for the codecs that have it. A decoder that starts but gives
//! back another picture, such as one in a memory layout the conversion
//! after it misreads, is not taken.

use vitral_proto::{Chroma, Codec};

/// The probe picture's size: above the smallest size of hardware decoders,
/// in whole blocks of 64.
pub(crate) const WIDTH: u32 = 320;
pub(crate) const HEIGHT: u32 = 192;

/// The bands' colours, as red, green and blue.
const BANDS: [(u8, u8, u8); 4] = [(192, 64, 64), (64, 192, 64), (64, 64, 192), (128, 128, 128)];

/// How far from the band's colour a decoded pixel may be, per channel: a
/// decoder may convert with BT.601 where the stream says BT.709, which moves
/// these colours by up to about 15.
const TOLERANCE: i32 = 40;

/// The probe stream of `codec` in `chroma`, if there is one.
pub(crate) fn stream(codec: Codec, chroma: Chroma) -> Option<&'static [u8]> {
    match (codec, chroma) {
        (Codec::H264, Chroma::Yuv420) => Some(include_bytes!("../probes/h264.bin")),
        (Codec::Hevc, Chroma::Yuv420) => Some(include_bytes!("../probes/hevc.bin")),
        (Codec::Hevc, Chroma::Yuv444) => Some(include_bytes!("../probes/hevc-444.bin")),
        (Codec::Av1, Chroma::Yuv420) => Some(include_bytes!("../probes/av1.bin")),
        (Codec::Av1, Chroma::Yuv444) => Some(include_bytes!("../probes/av1-444.bin")),
        (Codec::Vp9, Chroma::Yuv420) => Some(include_bytes!("../probes/vp9.bin")),
        (Codec::H264 | Codec::Vp9, Chroma::Yuv444) => None,
    }
}

/// True if `picture`, XRGB8888 of the probe's size, shows the four bands:
/// looked at in the middle of each, at the top, the middle and the bottom.
pub(crate) fn looks_right(picture: &[u32]) -> bool {
    let (width, height) = (WIDTH as usize, HEIGHT as usize);
    if picture.len() != width * height {
        return false;
    }
    let near = |pixel: u32, (r, g, b): (u8, u8, u8)| {
        let channel = |shift: u32, want: u8| {
            (i32::from((pixel >> shift) as u8) - i32::from(want)).abs() <= TOLERANCE
        };
        channel(16, r) && channel(8, g) && channel(0, b)
    };
    BANDS.iter().enumerate().all(|(band, &colour)| {
        let x = band * 80 + 40;
        [16, height / 2, height - 16]
            .iter()
            .all(|&y| near(picture[y * width + x], colour))
    })
}

/// The probe picture itself, for tests.
#[cfg(test)]
pub(crate) fn picture() -> Vec<u32> {
    (0..HEIGHT as usize * WIDTH as usize)
        .map(|i| {
            let (r, g, b) = BANDS[(i % WIDTH as usize) / 80];
            u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
        })
        .collect()
}
