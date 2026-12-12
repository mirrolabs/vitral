// SPDX-License-Identifier: AGPL-3.0-only
//! The sum of a cell's pixels, which the black box's watch compares.

use vitral_proto::Rect;

/// A 4-lane unrolled FNV-1a sum of the pixels of `cell` in `pixels`, `width`
/// wide, breaking the serial multiply dependency chain across 4 pixels at once.
pub(super) fn sum(pixels: &[u32], width: u32, cell: Rect) -> u64 {
    const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let (mut h0, mut h1, mut h2, mut h3) = (BASIS, BASIS ^ 1, BASIS ^ 2, BASIS ^ 3);
    for y in cell.y..cell.y + cell.h {
        let from = (y * width + cell.x) as usize;
        let row = &pixels[from..from + cell.w as usize];
        let chunks = row.chunks_exact(4);
        let rem = chunks.remainder();
        for c in chunks {
            h0 = (h0 ^ u64::from(c[0] & 0x00ff_ffff)).wrapping_mul(PRIME);
            h1 = (h1 ^ u64::from(c[1] & 0x00ff_ffff)).wrapping_mul(PRIME);
            h2 = (h2 ^ u64::from(c[2] & 0x00ff_ffff)).wrapping_mul(PRIME);
            h3 = (h3 ^ u64::from(c[3] & 0x00ff_ffff)).wrapping_mul(PRIME);
        }
        for &p in rem {
            h0 = (h0 ^ u64::from(p & 0x00ff_ffff)).wrapping_mul(PRIME);
        }
    }
    ((h0 ^ h1.rotate_left(13)).wrapping_mul(PRIME) ^ h2.rotate_left(29)).wrapping_mul(PRIME)
        ^ h3.rotate_left(47)
}
