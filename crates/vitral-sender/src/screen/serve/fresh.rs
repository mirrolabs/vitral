// SPDX-License-Identifier: AGPL-3.0-only
//! What changed on the screen since a receiver's last frame: a scroll copy
//! found there is content that scrolls; one found in exact pixels that only
//! catch up is not.
//!
//! The engine has the receiver copy rows it already holds wherever an exact
//! update finds them moved ([`vitral_engine::Engine::update_layer`]). In
//! what changed since the last frame, that is content that scrolls: what
//! changes then stays exact for a moment, copied as it goes
//! ([`Latest::scrolled`]), and a finger's drag that brought it is a scroll
//! ([`Latest::drag_frame`]). In exact pixels that only catch up, those that
//! go below the video once a finger's drag lifted, it is not: the page came
//! to rest at whole rows some 150 ms before, and the receiver held it from
//! before the drag. Taken as a scroll, such a copy held the video back for
//! 1.5 s; the video layer, its tiles back to exact, rested at once, and a
//! page that painted meanwhile went exactly, in 7 to 15 bands.

use std::collections::HashSet;
use std::time::Instant;

use vitral_proto::Rect;

use super::Latest;
use crate::motion::TILE;

/// The tiles that changed since a frame.
pub(super) struct Fresh(HashSet<(u32, u32)>);

impl Fresh {
    /// The tiles that pictures which arrived after `since` changed, and
    /// when the latest of them arrived: what to look from next.
    pub(super) fn since(latest: &Latest, since: Option<Instant>) -> (Self, Option<Instant>) {
        let (tiles, at) = latest.tiles_since(since, (0, 0));
        (Self(tiles.into_iter().collect()), at)
    }

    /// True if `area`, on the screen, reaches a tile that changed.
    pub(super) fn reaches(&self, area: Rect) -> bool {
        let columns = area.x / TILE..(area.x + area.w).div_ceil(TILE);
        (area.y / TILE..(area.y + area.h).div_ceil(TILE)).any(|row| {
            columns
                .clone()
                .any(|column| self.0.contains(&(column, row)))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn only_what_changed_since_the_last_frame_is_fresh() {
        let latest = Latest::default();
        let start = Instant::now();
        let (w, h) = (320u32, 320u32);
        let record = |at: Instant, area: Rect| {
            latest.record_with((w, h), at, |_, rows| {
                rows.clear();
                rows.resize(h as usize, None);
                for row in &mut rows[area.y as usize..(area.y + area.h) as usize] {
                    *row = Some((area.x, area.x + area.w - 1));
                }
                Some(Some(area))
            });
        };
        record(start, Rect::new(0, 0, w, h));
        record(start, Rect::new(0, 0, 64, 64));
        let (fresh, seen) = Fresh::since(&latest, None);
        assert!(fresh.reaches(Rect::new(40, 40, 10, 10)));
        assert!(!fresh.reaches(Rect::new(96, 96, 64, 64)));
        // Nothing since: a copy below is no scroll.
        let (fresh, seen) = Fresh::since(&latest, seen);
        assert!(!fresh.reaches(Rect::new(0, 0, w, h)));
        // A picture after the last frame changed the bottom right.
        record(
            start + Duration::from_millis(16),
            Rect::new(256, 256, 64, 64),
        );
        let (fresh, _) = Fresh::since(&latest, seen);
        assert!(fresh.reaches(Rect::new(0, 280, w, 8)));
        assert!(!fresh.reaches(Rect::new(0, 0, w, 200)));
    }
}
