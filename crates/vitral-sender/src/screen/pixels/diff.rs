// SPDX-License-Identifier: AGPL-3.0-only
//! SIMD-friendly 16-pixel (64-byte) row diffing and copying for screen updates.

use super::bgra;

/// Pixels compared or copied per SIMD-friendly cache-line block (64 bytes).
const DIFF_BLOCK: usize = 16;
/// Clears the alpha byte of two packed little-endian BGRA pixels at once so
/// LLVM emits wide vector loads (`movdqu` + `pand`) instead of byte gathers.
const BGRA_MASK64: u64 = 0x00ff_ffff_00ff_ffff;

pub(super) trait RowPixel: Copy + Send + Sync {
    fn one(self, p: &[u8]) -> u32;
    fn block_differs(self, to: &[u32; DIFF_BLOCK], from: &[u8; DIFF_BLOCK * 4]) -> bool;
    fn copy_block(self, to: &mut [u32; DIFF_BLOCK], from: &[u8; DIFF_BLOCK * 4]);
}

#[derive(Clone, Copy)]
pub(super) struct Bgra;

impl RowPixel for Bgra {
    #[inline(always)]
    fn one(self, p: &[u8]) -> u32 {
        bgra(p)
    }

    #[inline(always)]
    fn block_differs(self, to: &[u32; DIFF_BLOCK], from: &[u8; DIFF_BLOCK * 4]) -> bool {
        let mut diff = 0u64;
        for (t, f) in to.chunks_exact(2).zip(from.chunks_exact(8)) {
            if let Ok(arr) = <[u8; 8]>::try_from(f) {
                let cur = u64::from(t[0]) | (u64::from(t[1]) << 32);
                let raw = u64::from_le_bytes(arr);
                diff |= cur ^ (raw & BGRA_MASK64);
            }
        }
        diff != 0
    }

    #[inline(always)]
    fn copy_block(self, to: &mut [u32; DIFF_BLOCK], from: &[u8; DIFF_BLOCK * 4]) {
        for (t, f) in to.chunks_exact_mut(2).zip(from.chunks_exact(8)) {
            if let Ok(arr) = <[u8; 8]>::try_from(f) {
                let masked = u64::from_le_bytes(arr) & BGRA_MASK64;
                t[0] = masked as u32;
                t[1] = (masked >> 32) as u32;
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct FnPixel<F>(pub(super) F);

impl<F: Fn(&[u8]) -> u32 + Copy + Send + Sync> RowPixel for FnPixel<F> {
    #[inline(always)]
    fn one(self, p: &[u8]) -> u32 {
        (self.0)(p)
    }

    #[inline(always)]
    fn block_differs(self, to: &[u32; DIFF_BLOCK], from: &[u8; DIFF_BLOCK * 4]) -> bool {
        let mut diff = 0u32;
        for (&t, p) in to.iter().zip(from.chunks_exact(4)) {
            diff |= t ^ (self.0)(p);
        }
        diff != 0
    }

    #[inline(always)]
    fn copy_block(self, to: &mut [u32; DIFF_BLOCK], from: &[u8; DIFF_BLOCK * 4]) {
        for (t, p) in to.iter_mut().zip(from.chunks_exact(4)) {
            *t = (self.0)(p);
        }
    }
}

/// Compares `to` against packed 4-byte pixels in `from` using 16-pixel
/// (64-byte) blocks for LLVM auto-vectorization, updates the changed span
/// `first..=last`, and returns `Some((first, last))` when any pixel changed.
pub(super) fn diff_and_copy_row<P: RowPixel>(
    to: &mut [u32],
    from: &[u8],
    pixel: P,
) -> Option<(usize, usize)> {
    let w = to.len();
    let blocks = w / DIFF_BLOCK;
    let tail_start = blocks * DIFF_BLOCK;

    let mut first_block = None;
    for (b, (to_blk, from_blk)) in to
        .chunks_exact(DIFF_BLOCK)
        .zip(from.chunks_exact(DIFF_BLOCK * 4))
        .enumerate()
    {
        if let (Ok(tb), Ok(fb)) = (
            <&[u32; DIFF_BLOCK]>::try_from(to_blk),
            <&[u8; DIFF_BLOCK * 4]>::try_from(from_blk),
        ) {
            if pixel.block_differs(tb, fb) {
                first_block = Some(b);
                break;
            }
        }
    }

    let first = if let Some(b) = first_block {
        let px0 = b * DIFF_BLOCK;
        let rel = to[px0..px0 + DIFF_BLOCK]
            .iter()
            .zip(from[px0 * 4..(px0 + DIFF_BLOCK) * 4].chunks_exact(4))
            .position(|(&t, p)| t != pixel.one(p))
            .unwrap_or(0);
        px0 + rel
    } else {
        let tail_to = &mut to[tail_start..];
        let tail_from = &from[tail_start * 4..w * 4];
        let rel = tail_to
            .iter()
            .zip(tail_from.chunks_exact(4))
            .position(|(&t, p)| t != pixel.one(p))?;
        let tail_last = tail_to[rel..]
            .iter()
            .zip(tail_from[rel * 4..].chunks_exact(4))
            .rposition(|(&t, p)| t != pixel.one(p))
            .unwrap_or(0)
            + rel;
        for (t, p) in tail_to[rel..=tail_last]
            .iter_mut()
            .zip(tail_from[rel * 4..(tail_last + 1) * 4].chunks_exact(4))
        {
            *t = pixel.one(p);
        }
        return Some((tail_start + rel, tail_start + tail_last));
    };

    let last = if let Some(rel) = to[tail_start..]
        .iter()
        .zip(from[tail_start * 4..w * 4].chunks_exact(4))
        .rposition(|(&t, p)| t != pixel.one(p))
    {
        tail_start + rel
    } else {
        let start_b = first_block.unwrap_or(0);
        let mut last_idx = first;
        for b in (start_b..blocks).rev() {
            let px0 = b * DIFF_BLOCK;
            let to_blk = &to[px0..px0 + DIFF_BLOCK];
            let from_blk = &from[px0 * 4..(px0 + DIFF_BLOCK) * 4];
            if let (Ok(tb), Ok(fb)) = (
                <&[u32; DIFF_BLOCK]>::try_from(to_blk),
                <&[u8; DIFF_BLOCK * 4]>::try_from(from_blk),
            ) {
                if pixel.block_differs(tb, fb) {
                    let rel = to_blk
                        .iter()
                        .zip(from_blk.chunks_exact(4))
                        .rposition(|(&t, p)| t != pixel.one(p))
                        .unwrap_or(0);
                    last_idx = px0 + rel;
                    break;
                }
            }
        }
        last_idx
    };

    let dst = &mut to[first..=last];
    let src = &from[first * 4..(last + 1) * 4];
    let mut dst_chunks = dst.chunks_exact_mut(DIFF_BLOCK);
    let mut src_chunks = src.chunks_exact(DIFF_BLOCK * 4);
    for (d, s) in (&mut dst_chunks).zip(&mut src_chunks) {
        if let (Ok(db), Ok(sb)) = (
            <&mut [u32; DIFF_BLOCK]>::try_from(d),
            <&[u8; DIFF_BLOCK * 4]>::try_from(s),
        ) {
            pixel.copy_block(db, sb);
        }
    }
    for (t, p) in dst_chunks
        .into_remainder()
        .iter_mut()
        .zip(src_chunks.remainder().chunks_exact(4))
    {
        *t = pixel.one(p);
    }
    Some((first, last))
}
