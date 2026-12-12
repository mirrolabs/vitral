// SPDX-License-Identifier: AGPL-3.0-only
//! Temporal differences for [`Encoding::Delta`] (spec §5.6.2).
//!
//! A delta update carries, for each byte of each pixel, the new byte minus
//! the byte the receiver holds there, modulo 256. Unchanged pixels become
//! zeros, and a colour that moves by one step everywhere becomes one
//! constant; both compress to almost nothing with the other encodings,
//! which store the differences. The receiver adds the differences to its
//! own pixels, so the result is exact.
//!
//! Subtraction rather than exclusive or: on a gradient one level lighter,
//! exclusive or gives `1`, `3`, `1`, `7` and so on where subtraction gives
//! `1` everywhere, and on re-drawn anti-aliased text the two are the same
//! size (`delta/tests.rs` measures both).

use crate::{encode, CodecError, Encoding, Policy};

/// The top bit of every byte of a pixel.
const HIGH: u32 = 0x8080_8080;
/// The seven low bits of every byte of a pixel.
const LOW: u32 = 0x7f7f_7f7f;
/// Updates of up to this many pixels are coded both plain and as a delta,
/// and the smaller kept; larger ones choose from a sample of their rows.
///
/// Coding twice costs little on small updates. On a 1900 by 800 update it
/// would add the 11 to 13 ms one coding takes, where choosing from a
/// sample adds under 1 ms (`delta/tests.rs`, release build).
const BOTH_WAYS_UP_TO: usize = 65_536;
/// Blocks of consecutive rows a large update is sampled with.
const SAMPLE_BLOCKS: usize = 6;
/// Rows of each sampled block: enough for the compressor to find what
/// repeats from one row of text to the next, as it does on the whole.
const BLOCK_ROWS: usize = 4;

/// `new` minus `old`, byte by byte, modulo 256.
#[inline]
const fn sub(new: u32, old: u32) -> u32 {
    // The top bit of each byte is set in `new` and cleared in `old` before
    // subtracting, so no byte borrows from the next; the XOR then gives each
    // top bit its true value.
    ((new | HIGH) - (old & LOW)) ^ ((new ^ !old) & HIGH)
}

/// `old` plus `difference`, byte by byte, modulo 256.
#[inline]
const fn add(old: u32, difference: u32) -> u32 {
    // The seven low bits of each byte add without carrying into the next;
    // the XOR then gives each top bit its true value.
    ((old & LOW) + (difference & LOW)) ^ ((old ^ difference) & HIGH)
}

/// The differences a delta update carries for `pixels` over `shown`: each
/// byte of each pixel minus the same byte of `shown`, modulo 256.
///
/// Both slices hold the same rectangle, row-major; extra values in the
/// longer one are ignored.
#[must_use]
pub fn differences(pixels: &[u32], shown: &[u32]) -> Vec<u32> {
    pixels
        .iter()
        .zip(shown)
        .map(|(&new, &old)| sub(new, old))
        .collect()
}

/// Adds `differences` to `shown`, byte by byte and modulo 256: the
/// receiver's side of [`differences`].
///
/// Values beyond the shorter slice are left as they are.
pub fn add_differences(shown: &mut [u32], differences: &[u32]) {
    for (old, &d) in shown.iter_mut().zip(differences) {
        *old = add(*old, d);
    }
}

/// Encodes `pixels`, which replace `shown` in the same rectangle of `width`
/// pixels per row, as a plain update or as an [`Encoding::Delta`], whichever
/// is smaller.
///
/// The delta's inner encoding is the one [`encode`] chooses for the
/// differences under the same `policy`, so it needs no feature the plain
/// update would not. Under [`Policy::RawOnly`], or when the slices differ in
/// length, the update is plain. Updates of more than 65 536 pixels are coded
/// one way only, chosen from a sample of their rows, so the sender spends
/// one pass over the pixels and a few rows of compression to choose.
#[must_use]
pub fn encode_over(
    pixels: &[u32],
    shown: &[u32],
    width: u32,
    policy: Policy,
) -> (Encoding, Vec<u8>) {
    if policy == Policy::RawOnly || shown.len() != pixels.len() || pixels.is_empty() {
        return encode(pixels, width, policy);
    }
    if pixels.len() <= BOTH_WAYS_UP_TO {
        let plain = encode(pixels, width, policy);
        let delta = encode_delta(&differences(pixels, shown), width, policy);
        return if delta.len() < plain.1.len() {
            (Encoding::Delta, delta)
        } else {
            plain
        };
    }
    if sample_prefers_delta(pixels, shown, width) {
        let delta = encode_delta(&differences(pixels, shown), width, policy);
        // A sample may miss; never send more than the raw pixels.
        if delta.len() < pixels.len() * 4 {
            return (Encoding::Delta, delta);
        }
    }
    encode(pixels, width, policy)
}

/// The data of an [`Encoding::Delta`] update whose `differences` are coded
/// as [`encode`] chooses under `policy`.
fn encode_delta(differences: &[u32], width: u32, policy: Policy) -> Vec<u8> {
    let (inner, data) = encode(differences, width, policy);
    let mut out = Vec::with_capacity(1 + data.len());
    out.push(inner as u8);
    out.extend_from_slice(&data);
    out
}

/// True if [`SAMPLE_BLOCKS`] blocks of rows spread over the update compress
/// smaller as differences than as pixels.
///
/// Both are measured as LZ4 of the planes [`Encoding::Packed`] stores, or of
/// the horizontal differences where the pixels' top bytes differ: the
/// cheapest compressor stands for every policy, since only the comparison
/// counts.
fn sample_prefers_delta(pixels: &[u32], shown: &[u32], width: u32) -> bool {
    let width = width.max(1) as usize;
    let rows = pixels.len() / width;
    if rows == 0 {
        return false;
    }
    let block = BLOCK_ROWS.min(rows);
    let step = ((rows - block) / SAMPLE_BLOCKS.saturating_sub(1).max(1)).max(1);
    let (mut plain, mut delta) = (0usize, 0usize);
    for y in (0..=rows - block).step_by(step).take(SAMPLE_BLOCKS) {
        let range = y * width..(y + block) * width;
        let new = &pixels[range.clone()];
        plain += sample_size(new, width as u32);
        delta += sample_size(&differences(new, &shown[range]), width as u32);
    }
    delta < plain
}

/// The LZ4 size of the planes of `pixels`, or of their horizontal
/// differences where the top bytes differ.
fn sample_size(pixels: &[u32], width: u32) -> usize {
    let filtered =
        crate::packed::planes(pixels, width).unwrap_or_else(|| crate::filter::sub(pixels, width));
    lz4_flex::block::compress(&filtered).len()
}

/// Decodes the data of an [`Encoding::Delta`] update into its
/// `expected_pixels` differences, rows of `width` pixels.
///
/// Fails if the data is empty, if its inner encoding is unknown or is
/// itself [`Encoding::Delta`], or if the inner data does not decode to
/// exactly that many values.
pub(crate) fn decode(
    data: &[u8],
    expected_pixels: usize,
    width: u32,
) -> Result<Vec<u32>, CodecError> {
    let (&inner, rest) = data.split_first().ok_or(CodecError::Corrupt)?;
    match Encoding::try_from(inner) {
        Ok(Encoding::Delta) | Err(_) => Err(CodecError::Corrupt),
        Ok(inner) => crate::decode(inner, rest, expected_pixels, width),
    }
}

/// The capability bits of the first word an [`Encoding::Delta`] update
/// needs, by the encoding of its differences and that encoding's form.
///
/// Returns 0 when that encoding is unknown or missing, which decoding
/// refuses. The bit of the second word, `caps::more::DELTA`, comes from
/// [`Encoding::cap_more`].
#[must_use]
pub fn needs(data: &[u8]) -> u32 {
    let Some((&inner, rest)) = data.split_first() else {
        return 0;
    };
    match Encoding::try_from(inner) {
        Ok(Encoding::Packed) => Encoding::Packed.cap() | crate::packed::needs(rest),
        Ok(inner) => inner.cap(),
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests;
