// SPDX-License-Identifier: AGPL-3.0-only
//! Video masks (`VideoMask`): where a video layer is shown, square tile by
//! square tile.
//!
//! Where the mask is clear, the layers below show through, so a sender can
//! send only the moving part of the screen as video and keep the rest exact
//! in the layers below.

use vitral_proto::Rect;

use crate::{Receiver, ReceiverError};

/// Where a video layer shows: one bit for each `tile`-pixel square, row by
/// row, the least significant bit of each byte first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mask {
    pub(crate) tile: u32,
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    pub(crate) bits: Vec<u8>,
}

impl Mask {
    /// The mask of a `width` by `height` layer, if `bits` has exactly one
    /// bit for each of its tiles.
    fn new(width: u32, height: u32, tile: u16, bits: Vec<u8>) -> Option<Self> {
        let tile = u32::from(tile);
        if tile == 0 {
            return None;
        }
        let (columns, rows) = (width.div_ceil(tile), height.div_ceil(tile));
        let count = u64::from(columns) * u64::from(rows);
        (bits.len() as u64 == count.div_ceil(8)).then_some(Self {
            tile,
            columns,
            rows,
            bits,
        })
    }

    /// True if the layer shows in tile (`column`, `row`).
    pub(crate) fn shows(&self, column: u32, row: u32) -> bool {
        let i = (row * self.columns + column) as usize;
        self.bits
            .get(i / 8)
            .is_some_and(|b| b & (1 << (i % 8)) != 0)
    }

    /// The columns from `x0` to `x1` (excluded) of the layer's row `y` where
    /// it shows, as runs of `(start, end)`.
    pub(crate) fn runs(&self, y: usize, x0: usize, x1: usize) -> Vec<(usize, usize)> {
        let tile = self.tile as usize;
        let row = (y / tile) as u32;
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut x = x0;
        while x < x1 {
            let end = ((x / tile + 1) * tile).min(x1);
            if self.shows((x / tile) as u32, row) {
                match runs.last_mut() {
                    Some(last) if last.1 == x => last.1 = end,
                    _ => runs.push((x, end)),
                }
            }
            x = end;
        }
        runs
    }

    /// The tiles where `self` and `other` differ, as a rectangle around
    /// them in the layer, if any do.
    fn changed(&self, other: &Mask) -> Option<Rect> {
        let mut around: Option<Rect> = None;
        for row in 0..self.rows {
            for column in 0..self.columns {
                if self.shows(column, row) != other.shows(column, row) {
                    let t = Rect::new(column * self.tile, row * self.tile, self.tile, self.tile);
                    around = Some(around.map_or(t, |a| a.union(t)));
                }
            }
        }
        around
    }
}

impl Receiver {
    /// Sets where video layer `layer` shows, from the next commit of its
    /// output on; only what changed is drawn again.
    pub(crate) fn set_video_mask(
        &mut self,
        layer: u32,
        tile: u16,
        bits: Vec<u8>,
    ) -> Result<(), ReceiverError> {
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        if l.video.is_none() {
            return Err(ReceiverError::NotVideoLayer(layer));
        }
        let mask = Mask::new(l.width, l.height, tile, bits).ok_or(ReceiverError::OutOfBounds)?;
        let whole = Mask {
            bits: vec![0xff; mask.bits.len()],
            ..mask.clone()
        };
        let changed = mask.changed(l.mask.as_ref().unwrap_or(&whole));
        l.mask = Some(mask);
        if let (Some(r), true) = (changed, l.visible) {
            let (output, x, y) = (l.output, l.x, l.y);
            let w = r.w.min(l.width - r.x);
            let h = r.h.min(l.height - r.y);
            self.damage(output, x + r.x as i32, y + r.y as i32, w, h);
        }
        Ok(())
    }

    /// The mask of video layer `layer`, or `None` when the whole layer is
    /// shown.
    ///
    /// Returns the side of its square tiles in pixels, the numbers of
    /// columns and rows of tiles, and one bit per tile, row by row, least
    /// significant bit of each byte first.
    pub fn video_mask(&self, layer: u32) -> Option<(u32, u32, u32, &[u8])> {
        let m = self.layers.get(&layer)?.mask.as_ref()?;
        Some((m.tile, m.columns, m.rows, &m.bits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mask_needs_a_bit_for_every_tile() {
        // 70 by 40 in tiles of 32: 3 by 2 tiles, 6 bits, one byte.
        assert!(Mask::new(70, 40, 32, vec![0b10_0001]).is_some());
        assert!(Mask::new(70, 40, 32, vec![]).is_none());
        assert!(Mask::new(70, 40, 32, vec![0, 0]).is_none());
        assert!(Mask::new(70, 40, 0, vec![0]).is_none());
    }

    #[test]
    fn runs_join_the_tiles_that_show() {
        // Tiles (0,0) and (1,0) show, (2,0) not; (2,1) shows.
        let m = Mask::new(70, 40, 32, vec![0b10_0011]).unwrap();
        assert_eq!(m.runs(5, 0, 70), vec![(0, 64)]);
        assert_eq!(m.runs(5, 10, 40), vec![(10, 40)]);
        assert_eq!(m.runs(35, 0, 70), vec![(64, 70)]);
        assert!(m.runs(35, 0, 60).is_empty());
        let none = Mask::new(70, 40, 32, vec![0]).unwrap();
        assert_eq!(m.changed(&none), Some(Rect::new(0, 0, 96, 64)));
        assert_eq!(m.changed(&m), None);
    }
}
