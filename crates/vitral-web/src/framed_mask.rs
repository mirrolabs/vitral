// SPDX-License-Identifier: AGPL-3.0-only
//! Where a video drawn straight shows: in the tiles its newest mask names,
//! but in each of them only once the picture on screen was decoded from a
//! frame given after the mask last added that tile ([`Need`]).
//!
//! A mask that names more tiles arrives before the pictures that fill them,
//! which the decoder hands over later, a slow decoder much later: shown at
//! once, those tiles showed the old picture held for the layer, pieces of
//! the screen out of place. A tile that left the video, changed exactly and
//! entered it again showed that old picture too, though an older mask had
//! named it. Tiles a mask takes away go at once; a tile it adds comes with
//! the first picture decoded from a frame given after it was added, and the
//! frame's exact pixels wait for that picture too ([`adds`]), so that the
//! screen changes whole.

/// A mask: the size of its tiles, its columns and rows, and its bits, a tile
/// each, least significant first.
pub type Mask = (u32, u32, u32, Vec<u8>);

/// For each tile of a video layer's mask, the first frame whose picture may
/// show there, as an index among the frames given to the layer's decoder.
///
/// A tile's index is set to that of the next frame each time a mask adds
/// the tile, and for every tile when the layer hides: whatever picture is on
/// screen then was decoded before the tile's exact pixels last changed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Need {
    /// The grid of the mask last seen: tile size, columns and rows.
    grid: (u32, u32, u32),
    /// The bits of the mask last seen, and each tile's index.
    bits: Vec<u8>,
    need: Vec<u64>,
    /// The index every tile needs at least: that of the next frame when the
    /// layer last hid, or took another grid.
    floor: u64,
}

impl Need {
    /// Notes the mask in force now, `mask` (`None`: the whole layer), while
    /// `next` is the index of the next frame given: the tiles `mask` names
    /// that the mask last noted did not need that frame's picture.
    pub fn mask(&mut self, mask: Option<&Mask>, next: u64) {
        let Some((tile, columns, rows, bits)) = mask.filter(|m| m.0 != 0) else {
            // The whole layer: every tile the last mask left out is added.
            for (i, need) in self.need.iter_mut().enumerate() {
                if self.bits.get(i / 8).is_none_or(|b| b & (1 << (i % 8)) == 0) {
                    *need = next;
                }
            }
            self.bits.fill(0xff);
            return;
        };
        let count = (columns.saturating_mul(*rows) as usize).min(bits.len().saturating_mul(8));
        if self.grid != (*tile, *columns, *rows) || self.need.len() != count {
            // Another grid: no tile of it is known to hold a picture.
            self.grid = (*tile, *columns, *rows);
            self.floor = self.floor.max(next);
            self.need = vec![next; count];
            self.bits = bits.clone();
            return;
        }
        for (i, need) in self.need.iter_mut().enumerate() {
            let named = |bits: &[u8]| bits.get(i / 8).is_some_and(|b| b & (1 << (i % 8)) != 0);
            if named(bits) && !named(&self.bits) {
                *need = next;
            }
        }
        self.bits.clone_from(bits);
    }

    /// The layer hid while `next` is the index of the next frame given: its
    /// exact pixels show below it meanwhile, so every tile needs a picture
    /// decoded from that frame or a later one.
    pub fn hide(&mut self, next: u64) {
        self.floor = self.floor.max(next);
        for need in &mut self.need {
            *need = (*need).max(next);
        }
    }

    /// Where the layer shows: the mask in force now, `current` (`None`: the
    /// whole layer, which shows as it is), narrowed to the tiles whose
    /// picture `on_screen`, the index of the frame the picture on screen was
    /// decoded from, is new enough for; no tile with no picture on screen.
    pub fn shown(&self, current: Option<Mask>, on_screen: Option<u64>) -> Option<Mask> {
        let mut mask = current?;
        if mask.0 == 0 {
            return Some(mask);
        }
        let same_grid = self.grid == (mask.0, mask.1, mask.2);
        for i in 0..mask.3.len() * 8 {
            let need = match self.need.get(i) {
                Some(&need) if same_grid => need.max(self.floor),
                _ => self.floor,
            };
            if on_screen.is_none_or(|shown| shown < need) {
                mask.3[i / 8] &= !(1 << (i % 8));
            }
        }
        Some(mask)
    }
}

/// True if `current` shows at least one tile of the video layer (`None`
/// means no mask is set, so the whole layer shows).
pub fn any_shown(current: Option<&Mask>) -> bool {
    current.is_none_or(|mask| mask.3.iter().any(|&b| b != 0))
}

/// True if `current`, the mask in force now (`None`: the whole layer),
/// shows a tile that `posted`, the bits the page was last told, does not
/// (`None`: none told yet, so the layer did not show straight).
pub fn adds(current: Option<&Mask>, posted: Option<&[u8]>) -> bool {
    match (current, posted) {
        (None, None) => false,
        (None, Some(posted)) => posted.iter().any(|&b| b != 0xff),
        (Some(mask), None) => mask.3.iter().any(|&b| b != 0),
        (Some(mask), Some(posted)) => {
            mask.3.len() != posted.len()
                || mask
                    .3
                    .iter()
                    .zip(posted)
                    .any(|(&now, &was)| now & !was != 0)
        }
    }
}

/// Keeps any tiles previously shown in `posted` while exact pixel uploads for
/// the underlying screen texture are still waiting to be sent to the page,
/// preventing a shrinking video mask from uncovering stale pixels underneath.
pub fn hold_removed(next: Mask, posted: Option<&Mask>) -> Mask {
    let Some(prev) = posted else {
        return next;
    };
    // Expanding back to the full unmasked layer never uncovers screen pixels.
    if next.0 == 0 {
        return next;
    }
    // Shrinking from the full unmasked layer to a tile mask waits for DRAW.
    if prev.0 == 0 {
        return prev.clone();
    }
    if (prev.0, prev.1, prev.2) != (next.0, next.1, next.2) || prev.3.len() != next.3.len() {
        return next;
    }
    let mut held = next;
    for (bits, &was) in held.3.iter_mut().zip(&prev.3) {
        *bits |= was;
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_mask_shows_no_tiles_and_no_mask_shows_all() {
        assert!(any_shown(None));
        assert!(!any_shown(Some(&mask(&[0, 0]))));
        assert!(any_shown(Some(&mask(&[0, 0b0010]))));
    }

    #[test]
    fn a_mask_adds_tiles_only_where_the_page_showed_none() {
        let m = mask(&[0b0110, 0]);
        assert!(adds(Some(&m), Some(&[0b0010, 0])));
        assert!(!adds(Some(&m), Some(&[0b0111, 0])));
        assert!(adds(Some(&m), None));
        assert!(!adds(Some(&mask(&[0, 0])), None));
        // The whole layer after some of it.
        assert!(adds(None, Some(&[0b0110, 0])));
        assert!(!adds(None, None));
    }

    fn mask(bits: &[u8]) -> Mask {
        (32, 8, 2, bits.to_vec())
    }

    #[test]
    fn tiles_added_wait_for_their_picture_tiles_taken_away_go_at_once() {
        // Frame 0 was given with tiles 0 and 1, and its picture is on
        // screen; the newest mask names 1 and 2: only 1 shows until the
        // picture of frame 1 comes for 2.
        let mut need = Need::default();
        need.mask(Some(&mask(&[0b0011, 0])), 0);
        need.mask(Some(&mask(&[0b0110, 0])), 1);
        let now = need.shown(Some(mask(&[0b0110, 0])), Some(0));
        assert_eq!(now, Some(mask(&[0b0010, 0])));
        // Once its picture comes, the mask holds.
        let later = need.shown(Some(mask(&[0b0110, 0])), Some(1));
        assert_eq!(later, Some(mask(&[0b0110, 0])));
    }

    #[test]
    fn a_tile_that_left_and_came_back_waits_for_a_picture_given_since() {
        // Tile 1 showed the picture of frame 0, left the video, changed
        // exactly, and is named again while frame 0's picture is still on
        // screen: that picture is older than its exact pixels.
        let mut need = Need::default();
        need.mask(Some(&mask(&[0b0011, 0])), 0);
        need.mask(Some(&mask(&[0b0001, 0])), 1);
        need.mask(Some(&mask(&[0b0011, 0])), 1);
        let current = || Some(mask(&[0b0011, 0]));
        assert_eq!(need.shown(current(), Some(0)), Some(mask(&[0b0001, 0])));
        // A decoder that holds a frame hands over frame 0's picture again
        // for frame 1: still too old. Frame 1's own opens the tile.
        assert_eq!(need.shown(current(), Some(1)), Some(mask(&[0b0011, 0])));
        // A tile named all along needs nothing new.
        need.mask(Some(&mask(&[0b0011, 0])), 5);
        assert_eq!(need.shown(current(), Some(1)), Some(mask(&[0b0011, 0])));
    }

    #[test]
    fn with_no_picture_no_tile_shows_and_the_whole_layer_holds() {
        let mut need = Need::default();
        need.mask(Some(&mask(&[1, 0])), 0);
        assert_eq!(need.shown(Some(mask(&[1, 0])), None), Some(mask(&[0, 0])));
        assert_eq!(need.shown(None, Some(0)), None);
        // A mask of the whole layer has no tile to close.
        let whole: Mask = (0, 0, 0, Vec::new());
        assert_eq!(need.shown(Some(whole.clone()), None), Some(whole));
        // Another grid: its tiles need the next frame's picture.
        let other: Mask = (16, 16, 4, vec![0xff; 8]);
        need.mask(Some(&other), 3);
        assert_eq!(
            need.shown(Some(other.clone()), Some(2)).unwrap().3,
            vec![0; 8]
        );
        assert_eq!(need.shown(Some(other.clone()), Some(3)), Some(other));
    }

    #[test]
    fn a_layer_hidden_since_its_last_picture_opens_no_tile() {
        // Hidden after frame 4, shown again with tiles 1 and 2 while the
        // picture on screen is from before it hid: nothing opens until a
        // picture decoded since.
        let mut need = Need::default();
        need.mask(Some(&mask(&[0b0110, 0])), 0);
        need.hide(5);
        let again = need.shown(Some(mask(&[0b0110, 0])), Some(4));
        assert_eq!(again, Some(mask(&[0, 0])));
        let since = need.shown(Some(mask(&[0b0110, 0])), Some(5));
        assert_eq!(since, Some(mask(&[0b0110, 0])));
        // The whole layer, then tiles again: those the whole layer added
        // need the frame given after it.
        need.mask(None, 7);
        need.mask(Some(&mask(&[0b1111, 0])), 9);
        let after = need.shown(Some(mask(&[0b1111, 0])), Some(6));
        assert_eq!(after, Some(mask(&[0b0110, 0])));
    }

    #[test]
    fn hold_removed_keeps_previous_tiles_until_exact_draw_flushes() {
        let prev = mask(&[0b0111, 0]);
        let next = mask(&[0b1010, 0]);
        // New tile (bit 3) opens immediately while removed tiles (bits 0, 2) wait.
        assert_eq!(hold_removed(next, Some(&prev)), mask(&[0b1111, 0]));
        // Shrinking from full layer (tile = 0) waits until draw flushes.
        let whole: Mask = (0, 0, 0, Vec::new());
        assert_eq!(hold_removed(mask(&[0b0010, 0]), Some(&whole)), whole);
        // Expanding to full layer never needs to wait.
        assert_eq!(hold_removed(whole.clone(), Some(&prev)), whole);
    }
}
