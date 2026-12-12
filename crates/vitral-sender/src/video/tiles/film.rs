// SPDX-License-Identifier: AGPL-3.0-only
//! Where a film plays among the tiles that show the video, as opposed to
//! what moves once: a window's animation, a menu, a page shown.
//!
//! A film's tiles wait longer before they go back to exact
//! ([`super::SETTLE`]) and stay in the video through its still moments
//! ([`super::hold`]). Anything else goes back as soon as it stands still
//! ([`super::SETTLE_QUICK`]). Taken for a film, a window minimized over a
//! page where a caret blinked kept the page's tiles in the video for
//! seconds, with the video's last picture of the window over them.
//!
//! Where the windows are listed, a film plays in the tiles of a window
//! that plays steadily ([`crate::windows_map::Fence::plays`]). Elsewhere a
//! region of the video is a film's once one of its tiles has changed in
//! pictures no more than `recall::STREAK_GAP` apart for [`FILM_AFTER`].
//! Tiles of a window that animates never are a film's.

use std::time::{Duration, Instant};

use super::hold::PLAYS;
use super::{Tiles, SETTLE, SETTLE_QUICK};

/// How long a tile must keep changing for its region to be a film's,
/// without a window list: longer than a window's or a menu's animation, 200
/// to 500 ms, and as long as a window plays before it is steady.
pub(super) const FILM_AFTER: Duration = Duration::from_secs(1);

impl Tiles {
    /// For each tile, whether a film plays in its region of the video at
    /// `now`; false for the tiles that show no video.
    pub(super) fn films(&self, now: Instant) -> Vec<bool> {
        let mut film = vec![false; self.shown.len()];
        for region in self.regions() {
            if region.iter().any(|&i| self.plays(i, now)) {
                for i in region {
                    film[i] = true;
                }
            }
        }
        film
    }

    /// True if tile `i` is a film's at `now`, of itself.
    fn plays(&self, i: usize, now: Instant) -> bool {
        if self.recall.eager[i] {
            return false;
        }
        self.fence
            .plays(i)
            .unwrap_or_else(|| self.streak_of(i, now) >= FILM_AFTER)
    }

    /// How long tile `i` has kept changing, if its last change is within
    /// [`PLAYS`] of `now`; zero otherwise.
    fn streak_of(&self, i: usize, now: Instant) -> Duration {
        match self.recall.streak(i) {
            Some((since, last)) if now.saturating_duration_since(last) < PLAYS => {
                last.saturating_duration_since(since)
            }
            _ => Duration::ZERO,
        }
    }

    /// How long tile `i` must stay still before it goes back to exact, as
    /// of the last look: [`SETTLE`] where a film plays, else
    /// [`SETTLE_QUICK`].
    pub(super) fn settle_of(&self, i: usize) -> Duration {
        if self.film.get(i).copied().unwrap_or(false) {
            SETTLE
        } else {
            SETTLE_QUICK
        }
    }
}
