// SPDX-License-Identifier: AGPL-3.0-only
//! A lossless spatial filter applied before LZ4.
//!
//! Each byte is stored as the difference from the same colour of the pixel
//! to its left. The first pixel of every row is stored unchanged. Gradients
//! and the flat colours of a desktop become runs of zeros, which LZ4 then
//! compresses; the picture stays exact.

/// Subtracts, byte by byte, the pixel to the left. `width` is the row length
/// in pixels. Returns little-endian bytes, one pixel after another.
pub fn sub(pixels: &[u32], width: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    if pixels.is_empty() {
        return out;
    }
    let width = row_width(pixels.len(), width);
    for row in pixels.chunks(width) {
        let mut prev = 0u32;
        for &px in row {
            out.extend_from_slice(&sub_bytes(px, prev).to_le_bytes());
            prev = px;
        }
    }
    out
}

/// Reverses [`sub`] in place, on the filtered bytes as they lie in memory,
/// four to a pixel. `width` is the row length in pixels. Always returns
/// true: every filtered input has an exact inverse.
pub fn unsub(pixels: &mut [u32], width: u32) -> bool {
    if pixels.is_empty() {
        return true;
    }
    let width = row_width(pixels.len(), width);
    for row in pixels.chunks_mut(width) {
        let mut prev = 0u32;
        for px in row {
            *px = add_bytes(*px, prev);
            prev = *px;
        }
    }
    true
}

/// `a + b` independently in each byte, the four at once: the low seven bits
/// of each are added without a carry reaching the next byte, and the top
/// bit is put back by parity. The bytes stay where they are in memory, in
/// either byte order.
fn add_bytes(a: u32, b: u32) -> u32 {
    const LOW: u32 = 0x7f7f_7f7f;
    ((a & LOW) + (b & LOW)) ^ ((a ^ b) & !LOW)
}

/// Row length that divides `pixels`: `width` when it does, otherwise one row.
fn row_width(pixels: usize, width: u32) -> usize {
    let width = width as usize;
    if width > 0 && pixels % width == 0 {
        width
    } else {
        pixels
    }
}

/// `a - b` independently in each byte, so a borrow never crosses a colour.
fn sub_bytes(a: u32, b: u32) -> u32 {
    let a = a.to_le_bytes();
    let b = b.to_le_bytes();
    u32::from_le_bytes([
        a[0].wrapping_sub(b[0]),
        a[1].wrapping_sub(b[1]),
        a[2].wrapping_sub(b[2]),
        a[3].wrapping_sub(b[3]),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_of_a_gradient_becomes_ones() {
        let pixels: Vec<u32> = (0..4).map(|x| x | (x << 8) | (x << 16)).collect();
        let filtered = sub(&pixels, 4);
        assert_eq!(
            filtered,
            [
                0, 0, 0, 0, // first pixel, unchanged (0)
                1, 1, 1, 0, // each colour grew by 1; the pad byte stays 0
                1, 1, 1, 0, 1, 1, 1, 0,
            ]
        );
        assert_eq!(restored(filtered, 4), pixels);
    }

    #[test]
    fn a_byte_that_wraps_does_not_change_the_next_colour() {
        // 0x001020ff then 0x00102100: the low byte wraps, the next does not.
        let pixels = [0x0010_20ff, 0x0010_2100];
        assert_eq!(restored(sub(&pixels, 2), 2), pixels);
    }

    /// The pixels `bytes`, filtered by [`sub`], stand for.
    fn restored(bytes: Vec<u8>, width: u32) -> Vec<u32> {
        let mut pixels: Vec<u32> = bytes
            .chunks_exact(4)
            .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert!(unsub(&mut pixels, width));
        pixels.iter().map(|&p| u32::from_le(p)).collect()
    }

    #[test]
    fn bytes_add_without_carrying_into_the_next() {
        for (a, b) in [
            (0xffff_ffffu32, 0x0101_0101u32),
            (0x8080_8080, 0x8080_8080),
            (0x7f00_ff80, 0x0180_017f),
            (0x1234_5678, 0x9abc_def0),
        ] {
            let (x, y) = (a.to_le_bytes(), b.to_le_bytes());
            let each: Vec<u8> = (0..4).map(|i| x[i].wrapping_add(y[i])).collect();
            assert_eq!(
                add_bytes(a, b).to_le_bytes().to_vec(),
                each,
                "{a:x} + {b:x}"
            );
        }
    }

    #[test]
    fn rows_restart_from_zero() {
        // Two rows of a gradient, each first pixel stored unchanged.
        let pixels: Vec<u32> = (0..8).map(|x| (x % 4) * 0x0003_0201).collect();
        assert_eq!(restored(sub(&pixels, 4), 4), pixels);
        // A width that does not divide the pixels makes one row.
        assert_eq!(restored(sub(&pixels, 3), 3), pixels);
    }
}
