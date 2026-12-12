// SPDX-License-Identifier: AGPL-3.0-only
//! A large change that a steady layer finds late, while hidden.
//!
//! A hidden layer shows again when a picture changed much of the screen
//! just now ([`crate::motion::Motion::burst`], within 100 ms). Over a
//! crowded link, flow control holds a frame for longer than that: a
//! browser's tab switched while the frames before were in flight was then
//! no longer a burst, went exactly, and a tablet painted the new page in
//! bands from the top over a second or more. For a steady layer
//! ([`super::super::VideoSettings::steady`]) the tiles that changed since
//! the layer's last look decide instead: a change of [`LATE_SHARE`] of them
//! shows the layer, and the change goes as one video picture, its exact
//! pixels below it after.

use std::time::Instant;

use super::super::ReceiverVideo;

/// The share of a layer's tiles, as a divisor, that the pictures since its
/// last look must have changed for a hidden steady layer to show: an
/// eighth, a page shown, not a menu or a clock.
pub(super) const LATE_SHARE: usize = 8;

/// True if `touched` tiles of a layer of `total`, changed since its last
/// look, show a hidden steady layer.
pub(super) fn late_burst(touched: usize, total: usize) -> bool {
    total > 0 && touched.saturating_mul(LATE_SHARE) >= total
}

impl ReceiverVideo {
    /// True if this steady layer, hidden, has to show for what changed since
    /// its last look, which `touched_since` gives as
    /// [`ReceiverVideo::follow_tiles`] takes it; false for a layer not
    /// steady, shown, not started or without tiles.
    pub fn missed_burst(
        &self,
        touched_since: impl FnOnce(Option<Instant>, (u32, u32)) -> (Vec<(u32, u32)>, Option<Instant>),
    ) -> bool {
        let Some(layer) = self.layer.as_ref() else {
            return false;
        };
        let Some(tiles) = layer.tiles.as_ref() else {
            return false;
        };
        if !self.steady || !layer.started || !layer.hidden || tiles.seen.is_none() {
            return false;
        }
        let (touched, _) = touched_since(tiles.seen, (layer.area.x, layer.area.y));
        late_burst(touched.len(), tiles.shown.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_shown_is_a_late_burst_a_menu_is_not() {
        // A tablet's 80 by 50 tiles.
        assert!(late_burst(3200, 4000));
        assert!(late_burst(500, 4000));
        assert!(!late_burst(257, 4000));
        assert!(!late_burst(0, 0));
    }
}
