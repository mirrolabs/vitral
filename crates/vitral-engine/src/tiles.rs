// SPDX-License-Identifier: AGPL-3.0-only
//! Tiles the receiver stores, so content that comes back is drawn from them
//! instead of being sent again (`caps::TILES`, spec §5.7a).
//!
//! Layers are cut into tiles of [`TILE`] by [`TILE`] pixels. When a stable
//! tile (unchanged for [`SETTLED_US`], such as the desktop behind a menu or
//! a window about to be minimised) is about to be overwritten, the receiver
//! is told to store it from the pixels it already has. When the new pixels
//! of a tile equal a stored tile exactly, the receiver draws the stored
//! one. A reopened menu, a restored window or a tab shown again then costs
//! a few bytes per tile instead of its pixels. The intermediate pictures of
//! an animation never settle and are not stored.
//!
//! The engine assigns slots in turn and keeps the same pixels as the
//! receiver in each, so both always agree on every slot. A tile is drawn
//! only when its pixels match exactly, so the picture is lossless.

use std::collections::HashMap;

use vitral_proto::{Message, Rect, TILE};

/// How long a tile must stay unchanged, in microseconds of the sender's
/// clock, for its pixels to be stored when it is overwritten.
const SETTLED_US: u64 = 250_000;

/// The engine's copy of the receiver's tile slots.
#[derive(Default)]
pub(crate) struct TileCache {
    /// For each slot, the hash and pixels of the tile it stores.
    slots: Vec<Option<(u64, Vec<u32>)>>,
    /// The slots, by the hash of their pixels.
    by_hash: HashMap<u64, Vec<u16>>,
    /// The slot the next tile is stored in.
    next: u16,
    /// For each layer, when each of its tiles last changed.
    changed: HashMap<u32, Vec<u64>>,
    /// The sender's clock at the last commit, in microseconds.
    pub(crate) now: u64,
}

/// A layer as the receiver holds it: its identifier, size and pixels.
pub(crate) struct Held<'a> {
    pub(crate) layer: u32,
    pub(crate) size: (u32, u32),
    pub(crate) pixels: &'a mut [u32],
}

impl TileCache {
    /// Forgets when the tiles of `layer` changed, after the layer was
    /// destroyed.
    pub(crate) fn forget_layer(&mut self, layer: u32) {
        self.changed.remove(&layer);
    }

    /// Handles each whole tile of `held` inside `rect` that `bands` touch
    /// and the `new` pixels of `rect` change.
    ///
    /// A stable tile is stored before it is overwritten. A tile whose new
    /// pixels match a stored tile is drawn from it, and `held` takes those
    /// pixels. Returns whether any tile was drawn.
    pub(crate) fn apply(
        &mut self,
        held: Held<'_>,
        rect: Rect,
        new: &[u32],
        bands: &[Rect],
        slot_limit: u16,
        queue: &mut Vec<Message>,
    ) -> bool {
        let Held {
            layer,
            size: (width, height),
            pixels,
        } = held;
        let (columns, rows) = (width / TILE, height / TILE);
        let now = self.now;
        let grid = self.changed.entry(layer).or_default();
        if grid.len() != (columns * rows) as usize {
            *grid = vec![0; (columns * rows) as usize];
        }
        let mut drew = false;
        for (tx, ty) in tiles_touched(rect, bands, (columns, rows)) {
            let tile = Rect::new(tx * TILE, ty * TILE, TILE, TILE);
            let old = read(pixels, width, tile);
            let fresh = read_from(new, rect, tile);
            if old == fresh {
                continue;
            }
            let index = (ty * columns + tx) as usize;
            let settled = now.saturating_sub(self.changed[&layer][index]) >= SETTLED_US;
            if settled && !uniform(&old) {
                let hash = hash(&old);
                if self.find(hash, &old).is_none() {
                    let slot = self.store(hash, old, slot_limit);
                    queue.push(Message::TileKeep {
                        layer,
                        src: tile,
                        slot,
                    });
                }
            }
            if !uniform(&fresh) {
                if let Some(slot) = self.find(hash(&fresh), &fresh) {
                    queue.push(Message::TileDraw {
                        slot,
                        layer,
                        dst_x: tile.x,
                        dst_y: tile.y,
                    });
                    write(pixels, width, tile, &fresh);
                    drew = true;
                }
            }
            if let Some(at) = self.changed.get_mut(&layer).and_then(|g| g.get_mut(index)) {
                *at = now;
            }
        }
        drew
    }

    /// The slot that stores exactly `pixels`, whose hash is `hash`, if any.
    fn find(&self, hash: u64, pixels: &[u32]) -> Option<u16> {
        self.by_hash.get(&hash)?.iter().copied().find(|&slot| {
            self.slots
                .get(usize::from(slot))
                .and_then(Option::as_ref)
                .is_some_and(|(_, kept)| kept == pixels)
        })
    }

    /// Stores `pixels` in the next slot below `slot_limit`, replacing what
    /// the slot stored, and returns the slot.
    fn store(&mut self, hash: u64, pixels: Vec<u32>, slot_limit: u16) -> u16 {
        let limit = slot_limit.max(1);
        let slot = self.next % limit;
        self.next = (slot + 1) % limit;
        let index = usize::from(slot);
        if self.slots.len() <= index {
            self.slots.resize_with(index + 1, || None);
        }
        if let Some((old, _)) = self.slots[index].take() {
            if let Some(list) = self.by_hash.get_mut(&old) {
                list.retain(|&s| s != slot);
                if list.is_empty() {
                    self.by_hash.remove(&old);
                }
            }
        }
        self.slots[index] = Some((hash, pixels));
        self.by_hash.entry(hash).or_default().push(slot);
        slot
    }
}

/// The whole tiles of a grid of `columns` by `rows` that lie inside `rect`
/// and that `bands` touch, each listed once.
pub(crate) fn tiles_touched(
    rect: Rect,
    bands: &[Rect],
    (columns, rows): (u32, u32),
) -> Vec<(u32, u32)> {
    let first = (rect.x.div_ceil(TILE), rect.y.div_ceil(TILE));
    let last = (
        ((rect.x + rect.w) / TILE).min(columns),
        ((rect.y + rect.h) / TILE).min(rows),
    );
    let mut touched = Vec::new();
    for band in bands {
        let from = ((band.x / TILE).max(first.0), (band.y / TILE).max(first.1));
        let to = (
            (band.x + band.w).div_ceil(TILE).min(last.0),
            (band.y + band.h).div_ceil(TILE).min(last.1),
        );
        for ty in from.1..to.1 {
            for tx in from.0..to.0 {
                touched.push((tx, ty));
            }
        }
    }
    touched.sort_unstable_by_key(|&(x, y)| (y, x));
    touched.dedup();
    touched
}

/// The pixels of `tile` in a layer of `width` pixels per row.
pub(crate) fn read(pixels: &[u32], width: u32, tile: Rect) -> Vec<u32> {
    let mut out = Vec::with_capacity(tile.area() as usize);
    for row in tile.y..tile.y + tile.h {
        let start = (row * width + tile.x) as usize;
        out.extend_from_slice(&pixels[start..start + tile.w as usize]);
    }
    out
}

/// The pixels of `tile` within `new`, the pixels of `rect`, which contains
/// `tile`.
pub(crate) fn read_from(new: &[u32], rect: Rect, tile: Rect) -> Vec<u32> {
    let mut out = Vec::with_capacity(tile.area() as usize);
    for row in tile.y..tile.y + tile.h {
        let start = ((row - rect.y) * rect.w + tile.x - rect.x) as usize;
        out.extend_from_slice(&new[start..start + tile.w as usize]);
    }
    out
}

/// Writes `tile_pixels` at `tile` into a layer of `width` pixels per row.
pub(crate) fn write(pixels: &mut [u32], width: u32, tile: Rect, tile_pixels: &[u32]) {
    for (row, line) in tile_pixels.chunks_exact(tile.w as usize).enumerate() {
        let start = ((tile.y + row as u32) * width + tile.x) as usize;
        pixels[start..start + tile.w as usize].copy_from_slice(line);
    }
}

/// Returns true for a tile of one colour, which is cheap to send and not
/// worth a slot.
fn uniform(pixels: &[u32]) -> bool {
    pixels.iter().all(|&p| p == pixels[0])
}

fn hash(pixels: &[u32]) -> u64 {
    pixels.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &p| {
        (h ^ u64::from(p)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests;
