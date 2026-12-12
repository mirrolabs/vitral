// SPDX-License-Identifier: AGPL-3.0-only
//! What each recent picture changed, row by row, for the video layer's mask
//! ([`crate::video`]): the tiles of the layer's own grid every change
//! reaches, band by band of tiles, so that what changes together, a menu
//! opening, goes the same way whole, not part video and part exact in
//! bands a picture apart; and only those tiles, wherever the layer starts.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::motion::TILE;

/// How long what a picture changed is kept.
const KEPT: Duration = Duration::from_secs(1);

/// A row that changed, and its first and last column changed.
type Span = (u32, u32, u32);

/// The rows the recent pictures changed, with when each picture arrived.
#[derive(Default)]
pub(super) struct Touched {
    pictures: VecDeque<(Instant, Vec<Span>)>,
    /// When the latest picture forgotten arrived.
    forgot: Option<Instant>,
}

impl Touched {
    /// A picture that arrived at `at` changed, on each row `y`, the columns
    /// from `rows[y].0` to `rows[y].1`.
    pub(super) fn picture(&mut self, at: Instant, rows: &[Option<(u32, u32)>]) {
        let spans = rows
            .iter()
            .enumerate()
            .filter_map(|(y, r)| r.map(|(a, b)| (y as u32, a, b)))
            .collect();
        self.keep(at, spans);
    }

    fn keep(&mut self, at: Instant, spans: Vec<Span>) {
        while self
            .pictures
            .front()
            .is_some_and(|(t, _)| at.saturating_duration_since(*t) > KEPT)
        {
            self.forgot = self.pictures.pop_front().map(|(t, _)| t);
        }
        self.pictures.push_back((at, spans));
    }

    /// True if a picture that arrived after `since` was forgotten: a look
    /// that last saw the picture of `since` no longer learns from
    /// [`Self::since`] all that changed, as after a link stalled for longer
    /// than [`KEPT`]. False for a first look.
    pub(super) fn lost(&self, since: Option<Instant>) -> bool {
        since.is_some_and(|s| self.forgot.is_some_and(|forgot| forgot > s))
    }

    /// The tiles, as (column, row) of a grid that starts at `origin` on the
    /// screen, that pictures which arrived after `since` touched: in each
    /// band of tiles, from the first column any of its rows changed to the
    /// last. Also when the latest of them arrived.
    pub(super) fn since(
        &self,
        since: Option<Instant>,
        (x, y): (u32, u32),
    ) -> (Vec<(u32, u32)>, Option<Instant>) {
        let mut bands: std::collections::BTreeMap<u32, (u32, u32)> = Default::default();
        let mut latest = since;
        for (at, spans) in &self.pictures {
            if since.is_some_and(|s| *at <= s) {
                continue;
            }
            latest = Some(latest.map_or(*at, |l| l.max(*at)));
            for &(row, first, last) in spans {
                let (Some(row), Some(last)) = (row.checked_sub(y), last.checked_sub(x)) else {
                    continue;
                };
                let first = first.saturating_sub(x);
                let span = bands.entry(row / TILE).or_insert((first, last));
                *span = (span.0.min(first), span.1.max(last));
            }
        }
        let tiles = bands
            .into_iter()
            .flat_map(|(band, (first, last))| (first / TILE..=last / TILE).map(move |c| (c, band)))
            .collect();
        (tiles, latest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_opening_touches_every_tile_of_its_bands_whatever_rows_changed() {
        let at = Instant::now();
        let mut t = Touched::default();
        // Rows 0 to 63: a few rows of the first band, one of the second.
        let mut rows = vec![None; 64];
        rows[3] = Some((10, 40));
        rows[40] = Some((10, 100));
        t.picture(at, &rows);
        let (tiles, latest) = t.since(None, (0, 0));
        assert_eq!(tiles, vec![(0, 0), (1, 0), (0, 1), (1, 1), (2, 1), (3, 1)]);
        assert_eq!(latest, Some(at));
        // Nothing new since then.
        assert!(t.since(latest, (0, 0)).0.is_empty());
    }

    #[test]
    fn a_look_older_than_what_is_kept_lost_pictures() {
        let at = Instant::now();
        let mut t = Touched::default();
        let rows = vec![Some((0, 31)); 32];
        t.picture(at, &rows);
        let seen = t.since(None, (0, 0)).1;
        t.picture(at + Duration::from_millis(100), &rows);
        assert!(!t.lost(seen), "both pictures are kept");
        assert!(!t.lost(None), "a first look lost nothing");
        // A second later the picture of 100 ms is forgotten, unseen.
        t.picture(at + KEPT + Duration::from_millis(200), &rows);
        assert!(t.lost(seen));
        // A look that saw it lost nothing.
        assert!(!t.lost(Some(at + Duration::from_millis(100))));
    }

    #[test]
    fn on_a_grid_off_the_screen_s_only_the_tiles_reached() {
        let at = Instant::now();
        let mut t = Touched::default();
        // A grid 4 pixels right and 8 down: row 10, columns 10 to 30, is
        // its row 2, columns 6 to 26: one tile, not four.
        let mut rows = vec![None; 64];
        rows[10] = Some((10, 30));
        t.picture(at, &rows);
        assert_eq!(t.since(None, (4, 8)).0, vec![(0, 0)]);
        // Above or left of the grid: none.
        let mut rows = vec![None; 64];
        rows[2] = Some((0, 3));
        t.picture(at + Duration::from_millis(5), &rows);
        assert!(t.since(Some(at), (4, 8)).0.is_empty());
    }
}
