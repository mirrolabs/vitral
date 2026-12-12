// SPDX-License-Identifier: AGPL-3.0-only
//! Pixel arithmetic that both peers must compute identically: the fade of
//! [`crate::Message::LayerBlend`] and the hash of [`crate::Message::Check`].

/// Fades one XRGB8888 pixel as [`crate::Message::LayerBlend`] specifies.
///
/// Each colour channel `v` becomes `((v * alpha + 128) >> 8) + beta`,
/// clamped to 0..=255; `beta` holds the red, green and blue offsets. The
/// unused top byte is kept. The arithmetic is integer-only so that every
/// peer computes the same result.
#[must_use]
pub fn blend(pixel: u32, alpha: u16, beta: [i16; 3]) -> u32 {
    let channel = |shift: u32, beta: i16| {
        let v = (pixel >> shift) & 0xff;
        let faded = ((v * u32::from(alpha) + 128) >> 8) as i32 + i32::from(beta);
        (faded.clamp(0, 255) as u32) << shift
    };
    (pixel & 0xff00_0000) | channel(16, beta[0]) | channel(8, beta[1]) | channel(0, beta[2])
}

/// Hashes a picture for [`crate::Message::Check`]: 64-bit FNV-1a over the
/// RGB value of each pixel, row by row, ignoring the top byte.
///
/// Both peers get the same hash for the same pixels, and any differing
/// pixel changes it with high probability.
#[must_use]
pub fn picture_hash(pixels: impl IntoIterator<Item = u32>) -> u64 {
    pixels.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, p| {
        (hash ^ u64::from(p & 0x00FF_FFFF)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}
