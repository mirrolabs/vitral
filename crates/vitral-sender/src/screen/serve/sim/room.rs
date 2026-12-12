// SPDX-License-Identifier: AGPL-3.0-only
//! The exact updates of a steady screen in the simulation ([`super`]), as
//! `super::super::exact` sends them: the parts planned go in slices, in
//! order, until the frame's exact updates reach the bytes the link has room
//! for, and the rest waits. A pixel costs its bytes only where the device
//! lacks the picture: the engine sends what differs from what the device
//! holds.

use vitral_proto::Rect;

use crate::motion::TILE;

/// The rows of one slice (`super::super::exact`).
const SLICE_ROWS: u32 = 16;

/// What the sender knows the device holds exactly: for each row of pixels
/// and column of tiles, the picture its exact pixels are of.
pub(super) struct Mirror {
    columns: u32,
    height: u32,
    sent: Vec<u32>,
}

/// What went of a frame's parts.
#[derive(Default)]
pub(super) struct Went {
    pub parts: Vec<Rect>,
    pub bytes: usize,
    /// The pixels read and compared.
    pub pixels: u64,
    /// What waits for the next frames.
    pub left: Vec<Rect>,
}

impl Mirror {
    /// The mirror of a device that shows picture 0 of a screen of `w` by `h`.
    pub(super) fn new(w: u32, h: u32) -> Self {
        let columns = w.div_ceil(TILE);
        Self {
            columns,
            height: h,
            sent: vec![0; (h * columns) as usize],
        }
    }

    /// Sends `parts` of `picture` in order, within about `room` bytes: a
    /// pixel costs `per_pixel` bytes where the tile it is in changed
    /// (`last_changed`, by tile) since the device's exact pixels.
    pub(super) fn send(
        &mut self,
        parts: impl IntoIterator<Item = Rect>,
        picture: u32,
        last_changed: &[u32],
        (per_pixel, room): (f64, usize),
    ) -> Went {
        let mut went = Went::default();
        for part in parts {
            let bottom = (part.y + part.h).min(self.height);
            for y in (part.y..bottom).step_by(SLICE_ROWS as usize) {
                let slice = Rect::new(part.x, y, part.w, SLICE_ROWS.min(bottom - y));
                if went.bytes >= room {
                    went.left.push(slice);
                    continue;
                }
                went.bytes +=
                    (self.differs(slice, picture, last_changed) as f64 * per_pixel) as usize;
                went.pixels += slice.area();
                went.parts.push(slice);
            }
        }
        went
    }

    /// The pixels of `slice` the device lacks; the mirror holds `picture`
    /// there from now on.
    fn differs(&mut self, slice: Rect, picture: u32, last_changed: &[u32]) -> u64 {
        let mut pixels = 0;
        let right = slice.x + slice.w;
        for y in slice.y..slice.y + slice.h {
            for column in slice.x / TILE..right.div_ceil(TILE).min(self.columns) {
                let tile = ((y / TILE) * self.columns + column) as usize;
                let at = &mut self.sent[(y * self.columns + column) as usize];
                if *at < last_changed.get(tile).copied().unwrap_or(0) {
                    let (x0, x1) = (slice.x.max(column * TILE), right.min((column + 1) * TILE));
                    pixels += u64::from(x1 - x0);
                }
                *at = (*at).max(picture);
            }
        }
        pixels
    }
}
