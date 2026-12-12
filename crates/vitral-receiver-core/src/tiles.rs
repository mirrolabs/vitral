// SPDX-License-Identifier: AGPL-3.0-only
//! Tiles the receiver stores for the sender to draw again (spec §5.7a).
//!
//! Pixels the receiver already holds are stored in numbered slots, so
//! content that comes back (a reopened menu, a restored window, a tab shown
//! again) is drawn from them instead of being sent again.
//!
//! The sender chooses the slots and mirrors their contents, so both always
//! agree on what each slot holds. A slot holds at most [`TILE`] by [`TILE`]
//! pixels, and there are [`TILE_SLOTS`] slots, or [`TILE_SLOTS_4K`] with
//! `caps::TILES_4K`, so their memory is bounded whatever the sender asks. A
//! tile must fit in the layer it is drawn on, and the slot it is drawn from
//! must hold a tile.

use vitral_proto::{caps, Rect, TILE, TILE_SLOTS, TILE_SLOTS_4K};

use crate::{Receiver, ReceiverError};

/// A stored tile: its size and pixels.
struct Tile {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

/// The tile slots, filled as the sender asks.
#[derive(Default)]
pub(crate) struct Tiles {
    slots: Vec<Option<Tile>>,
}

impl Receiver {
    /// The number of tile slots this link may use.
    fn tile_slot_limit(&self) -> u16 {
        if self.negotiated.unwrap_or(0) & caps::TILES_4K != 0 {
            TILE_SLOTS_4K
        } else {
            TILE_SLOTS
        }
    }

    /// Stores the current pixels of `src` in `layer` in tile slot `slot`.
    pub(crate) fn keep_tile(&mut self, layer: u32, src: Rect, slot: u16) -> crate::Applied {
        if slot >= self.tile_slot_limit()
            || src.w == 0
            || src.h == 0
            || src.w > TILE
            || src.h > TILE
        {
            return Err(ReceiverError::LimitExceeded("tile"));
        }
        let l = self
            .layers
            .get(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        if l.video.is_some() {
            return Err(ReceiverError::IsVideoLayer(layer));
        }
        if !src.fits_in(l.width, l.height) {
            return Err(ReceiverError::OutOfBounds);
        }
        let mut pixels = Vec::with_capacity(src.area() as usize);
        for row in src.y..src.y + src.h {
            let start = (row * l.width + src.x) as usize;
            pixels.extend_from_slice(&l.pixels[start..start + src.w as usize]);
        }
        let slots = &mut self.tiles.slots;
        if slots.len() <= usize::from(slot) {
            slots.resize_with(usize::from(slot) + 1, || None);
        }
        slots[usize::from(slot)] = Some(Tile {
            width: src.w,
            height: src.h,
            pixels,
        });
        Ok(None)
    }

    /// Draws the tile stored in `slot` at (`dst_x`, `dst_y`) of `layer`.
    pub(crate) fn draw_tile(
        &mut self,
        slot: u16,
        layer: u32,
        dst_x: u32,
        dst_y: u32,
    ) -> crate::Applied {
        if slot >= self.tile_slot_limit() {
            return Err(ReceiverError::LimitExceeded("tile"));
        }
        let tile = self
            .tiles
            .slots
            .get(usize::from(slot))
            .and_then(Option::as_ref)
            .ok_or(ReceiverError::EmptyTile(slot))?;
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        if l.video.is_some() {
            return Err(ReceiverError::IsVideoLayer(layer));
        }
        let dst = Rect::new(dst_x, dst_y, tile.width, tile.height);
        if !dst.fits_in(l.width, l.height) {
            return Err(ReceiverError::OutOfBounds);
        }
        let width = tile.width as usize;
        for (row, line) in tile.pixels.chunks_exact(width).enumerate() {
            let start = (dst_y as usize + row) * l.width as usize + dst_x as usize;
            l.pixels[start..start + width].copy_from_slice(line);
        }
        if l.visible {
            let (out, x, y) = (
                l.output,
                l.x.saturating_add(dst_x as i32),
                l.y.saturating_add(dst_y as i32),
            );
            let (w, h) = (tile.width, tile.height);
            self.damage(out, x, y, w, h);
        }
        Ok(None)
    }
}
