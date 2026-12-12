// SPDX-License-Identifier: AGPL-3.0-only
//! Which changes the video layer shows, and one look at what changed.

use std::time::Instant;

use vitral_proto::Rect;

use super::Tiles;

/// A change of fewer tiles than this, apart from where the video shows,
/// goes exactly rather than as video: some 200 by 200 pixels.
const SMALL_CHANGE: usize = 40;
/// A change this many tiles high or wide at most goes exactly too: a band.
const THIN_CHANGE: u32 = 3;
/// While a finger draws ([`Tiles::follow`]), a change of this many tiles goes
/// as video, thin or not: a selection's edge as it grows, a window's edge
/// dragged; a clock's digits or a caret still go exactly.
const DRAWN_CHANGE: usize = 3;

/// What one look found changed ([`super::super::ReceiverVideo::follow_tiles`]):
/// the tiles that may show the video, those kept out of it, those of a
/// window that animates, and the latest picture's instant.
pub type Touched = (
    Vec<(u32, u32)>,
    Vec<(u32, u32)>,
    Vec<(u32, u32)>,
    Option<Instant>,
);

impl Tiles {
    /// One look at what changed while the layer shows: of the tiles
    /// `touched`, those worth it show the video ([`Self::worth_video`]),
    /// and those still for long enough go back to exact, their pixels
    /// going below the video now with the frame's, as one is sent anyway
    /// when tiles moved or something is `pending`. While a finger draws
    /// what does not scroll (`drag`), thin and small changes show the video
    /// too, and what it left goes back to exact only once all of it stands
    /// still or the finger lifts: a selection rectangle drawn over a photo
    /// went exactly, edge by edge, and what it covered was sent exactly
    /// again while the finger still moved. A tile that went back to exact
    /// lately enters the video again only once it keeps changing
    /// ([`super::recall`]). Returns whether tiles moved, and the parts to
    /// send exactly now.
    pub(super) fn follow(
        &mut self,
        touched: Vec<(u32, u32)>,
        now: Instant,
        pending: bool,
    ) -> (bool, Vec<Rect>) {
        self.note_changes(&touched, now);
        self.film = self.films(now);
        self.invalidate_shown(&touched);
        let components = self.components_worth_video(touched);
        let inside = self.recalled_components(components, now);
        self.moved(&inside, now);
        let moved = !inside.is_empty();
        let exact = self.settle_at(now, moved || pending);
        if !self.is_empty() {
            self.active_at(now);
        }
        (moved, exact)
    }

    /// Of the tiles that changed but are kept out of the video
    /// ([`crate::windows_map`]), those that show it still are old below and
    /// in the video's last picture: the video's next picture shows them as
    /// they are now, until they go back to exact. A window restored from
    /// maximized left the desktop where its title bar had been, a desktop
    /// that never plays, and a phone showed the old tabs and buttons there,
    /// in the video's last picture, until those tiles went back to exact.
    /// Returns whether one shows the video.
    pub(super) fn withheld(&mut self, withheld: &[(u32, u32)]) -> bool {
        self.invalidate_shown(withheld);
        withheld.iter().any(|&(c, r)| {
            c < self.columns && r < self.rows && self.shown[(r * self.columns + c) as usize]
        })
    }

    /// Marks every touched tile currently covered by video as stale and cancels
    /// any partial refill on it so the video mask can never clear over outdated
    /// screen pixels, even if its component is rejected or split.
    fn invalidate_shown(&mut self, touched: &[(u32, u32)]) {
        for &(c, r) in touched {
            if c >= self.columns || r >= self.rows {
                continue;
            }
            let i = (r * self.columns + c) as usize;
            if self.shown[i] {
                self.stale[i] = true;
                self.filling[i] = 0;
                self.filling_since[i] = None;
            }
        }
    }

    /// Of the tiles `touched`, those worth showing as video: changes that
    /// touch where the video shows, so that what moves together goes the
    /// same way, and large changes; small or thin ones elsewhere
    /// ([`SMALL_CHANGE`], [`THIN_CHANGE`]) go exactly: a taskbar button
    /// lit, a tooltip; the video's softer picture showing and leaving there
    /// read as a flicker. While a finger draws, all but the smallest
    /// ([`DRAWN_CHANGE`]).
    #[cfg(test)]
    pub(super) fn worth_video(&self, touched: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
        self.components_worth_video(touched)
            .into_iter()
            .flatten()
            .collect()
    }

    /// Connected components of `touched` worth showing as video.
    fn components_worth_video(&self, touched: Vec<(u32, u32)>) -> Vec<Vec<(u32, u32)>> {
        let index = |(c, r): (u32, u32)| (r * self.columns + c) as usize;
        let touched: Vec<(u32, u32)> = touched
            .into_iter()
            .filter(|&(c, r)| c < self.columns && r < self.rows)
            .collect();
        let mut marked = vec![false; self.shown.len()];
        for &t in &touched {
            marked[index(t)] = true;
        }
        let mut seen = vec![false; self.shown.len()];
        let mut kept = Vec::new();
        for &start in &touched {
            if seen[index(start)] {
                continue;
            }
            seen[index(start)] = true;
            let mut change = vec![start];
            let mut next = 0;
            while let Some(&(c, r)) = change.get(next) {
                next += 1;
                for nr in r.saturating_sub(1)..=(r + 1).min(self.rows - 1) {
                    for nc in c.saturating_sub(1)..=(c + 1).min(self.columns - 1) {
                        let j = index((nc, nr));
                        if marked[j] && !seen[j] {
                            seen[j] = true;
                            change.push((nc, nr));
                        }
                    }
                }
            }
            let near_video = change.iter().any(|&(c, r)| {
                (r.saturating_sub(1)..=(r + 1).min(self.rows - 1)).any(|nr| {
                    (c.saturating_sub(1)..=(c + 1).min(self.columns - 1))
                        .any(|nc| self.shown[index((nc, nr))])
                })
            });
            let span = |key: fn(&(u32, u32)) -> u32| {
                let (lo, hi) = change
                    .iter()
                    .map(key)
                    .fold((u32::MAX, 0), |(lo, hi), v| (lo.min(v), hi.max(v)));
                hi - lo + 1
            };
            let thin = span(|t| t.0) <= THIN_CHANGE || span(|t| t.1) <= THIN_CHANGE;
            let large = change.len() >= SMALL_CHANGE && !thin;
            let drawn = self.drag && change.len() >= DRAWN_CHANGE;
            let animates = change.iter().any(|&t| self.recall.eager[index(t)]);
            if near_video || large || drawn || animates {
                kept.push(change);
            }
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::SETTLE;
    use super::*;

    /// A selection's right edge, one tile wide and `rows` high, at `column`.
    fn edge(column: u32, rows: u32) -> Vec<(u32, u32)> {
        (2..2 + rows).map(|r| (column, r)).collect()
    }

    #[test]
    fn a_thin_edge_goes_exactly_unless_a_finger_draws() {
        let mut t = Tiles::new(640, 480); // 20 by 15 tiles
        assert!(t.worth_video(edge(10, 8)).is_empty());
        t.drag = true;
        assert_eq!(t.worth_video(edge(10, 8)).len(), 8);
        // The smallest changes still go exactly: a clock's digits.
        assert!(t.worth_video(vec![(18, 14), (19, 14)]).is_empty());
    }

    #[test]
    fn what_a_drawing_left_goes_back_once_the_finger_lifts() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        t.drag = true;
        // The edge moves right a tile each 50 ms: one region, moving.
        let mut at = start;
        for column in 2..12 {
            let (moved, exact) = t.follow(edge(column, 8), at, true);
            assert!(moved);
            assert!(exact.is_empty(), "nothing goes back while it draws");
            at += Duration::from_millis(50);
        }
        assert!(t.shown[3 * 20 + 3], "what it covered still shows the video");
        // Lifted, the edge still moving a moment: what it left goes back.
        t.drag = false;
        let (_, exact) = t.follow(edge(12, 8), at, true);
        assert!(!exact.is_empty(), "what stood still goes below the video");
        assert!(exact.iter().all(|r| r.x < 10 * 32), "{exact:?}");
    }

    #[test]
    fn a_drawing_that_pauses_goes_back_whole() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        t.drag = true;
        t.follow(edge(5, 8), start, true);
        t.follow(edge(6, 8), start + Duration::from_millis(50), true);
        // The finger rests: all of it still for SETTLE goes back.
        let still = start + Duration::from_millis(50) + SETTLE;
        let (_, exact) = t.follow(Vec::new(), still, false);
        assert!(!exact.is_empty());
    }

    #[test]
    fn a_tile_kept_out_of_the_video_that_shows_it_gets_a_new_picture() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        // A window maximized plays: its title bar, row 0, shows the video.
        let window: Vec<(u32, u32)> = (0..20).flat_map(|c| (0..10).map(move |r| (c, r))).collect();
        t.follow(window, start, true);
        assert!(t.shown[5]);
        // Restored: the desktop where its title bar was is kept out.
        let at = start + Duration::from_millis(30);
        (t.stale[5], t.stale[6]) = (false, false);
        assert!(t.withheld(&[(5, 0), (6, 0)]), "they show the video");
        assert!(t.stale[5] && t.stale[6], "their exact pixels below are old");
        t.follow(Vec::new(), at, true);
        // They go back to exact only once their exact pixels went.
        let (_, exact) = t.follow(Vec::new(), at + SETTLE, true);
        assert!(
            exact
                .iter()
                .any(|r| r.y == 0 && r.x <= 5 * 32 && r.x + r.w >= 7 * 32),
            "{exact:?}"
        );
        // Apart from the video, a tile kept out asks for no picture.
        assert!(!Tiles::new(640, 480).withheld(&[(5, 0)]));
    }

    #[test]
    fn a_thin_band_of_a_window_that_animates_shows_the_video() {
        let now = Instant::now();
        let mut t = Tiles::new(640, 480);
        let band: Vec<(u32, u32)> = (0..20).map(|c| (c, 13)).collect();
        assert!(t.worth_video(band.clone()).is_empty(), "thin: exactly");
        t.animate(&band);
        let (moved, _) = t.follow(band.clone(), now, true);
        assert!(moved && t.shown[13 * 20 + 5], "it animates: the video");
        // The next look, without it, forgets it.
        t.animate(&[]);
        assert!(t.worth_video(vec![(0, 2), (1, 2)]).is_empty());
    }

    #[test]
    fn touching_an_active_video_tile_invalidates_stale_and_cancels_partial_refill() {
        let mut t = Tiles::new(128, 128);
        let i = 0usize;
        t.shown[i] = true;
        t.stale[i] = false;
        t.filling[i] = 0xffff;
        t.filling_since[i] = Some(Instant::now());
        t.invalidate_shown(&[(0, 0)]);
        assert!(t.stale[i]);
        assert_eq!(t.filling[i], 0);
        assert!(t.filling_since[i].is_none());
    }
}
