// SPDX-License-Identifier: AGPL-3.0-only
//! A moved window's copy cut into square blocks, each compared and copied
//! on its own ([`crate::screen::Serving::window_aware`]).
//!
//! The engine copies a part only where most of its compared rows match
//! exactly. A window whose backdrop shows what is behind it, as Windows'
//! Mica and acrylic do, changes along every row of that backdrop as it
//! moves: a sidebar of it fails every row of the whole copy, and the whole
//! window went again. In blocks, those of the window's still content are
//! copied, and only the backdrop's go exactly. A block copied wrongly is
//! corrected by the update that follows, as any copy is.

use vitral_proto::Rect;

use super::{Moved, SMALLEST};

/// The side of a block, in pixels: a few rows of text, a sidebar's width.
const BLOCK: u32 = 128;
/// Most blocks a window's copy is cut into: each is a message and a
/// comparison; 256 cover a 2048 by 2048 window.
const MOST_BLOCKS: usize = 256;

/// The copies `parts`, each cut into blocks of [`BLOCK`] that move as it
/// does; a part narrower or lower than [`SMALLEST`] at an edge is left out,
/// as a part too small to be worth a copy.
///
/// The blocks are in the order the receiver may copy them one after the
/// other: those farthest along the move first, so that no block is copied
/// onto the place another is still to be copied from. In the reading
/// order, a window dragged down and right had most of its blocks fail the
/// comparison, their places already overwritten.
pub(crate) fn blocks(parts: &[Moved]) -> Vec<Moved> {
    let mut cut = cut(parts);
    cut.sort_by_key(|m| {
        let ahead = |src: u32, dst: u32| {
            let at = i64::from(src);
            if dst > src {
                -at
            } else {
                at
            }
        };
        (ahead(m.src.y, m.dst_y), ahead(m.src.x, m.dst_x))
    });
    cut
}

/// The blocks of `parts`, in the reading order of each.
fn cut(parts: &[Moved]) -> Vec<Moved> {
    let mut cut = Vec::new();
    for m in parts {
        let (dx, dy) = (
            i64::from(m.dst_x) - i64::from(m.src.x),
            i64::from(m.dst_y) - i64::from(m.src.y),
        );
        for y in (m.src.y..m.src.y + m.src.h).step_by(BLOCK as usize) {
            for x in (m.src.x..m.src.x + m.src.w).step_by(BLOCK as usize) {
                let w = BLOCK.min(m.src.x + m.src.w - x);
                let h = BLOCK.min(m.src.y + m.src.h - y);
                if w < SMALLEST || h < SMALLEST {
                    continue;
                }
                let (Ok(dst_x), Ok(dst_y)) = (
                    u32::try_from(i64::from(x) + dx),
                    u32::try_from(i64::from(y) + dy),
                ) else {
                    continue;
                };
                cut.push(Moved {
                    src: Rect::new(x, y, w, h),
                    dst_x,
                    dst_y,
                });
                if cut.len() >= MOST_BLOCKS {
                    return cut;
                }
            }
        }
    }
    cut
}

#[cfg(test)]
mod tests;
