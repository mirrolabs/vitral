// SPDX-License-Identifier: AGPL-3.0-only
//! The video tuned for a link whose rate and round trip vary, as a Wi-Fi
//! link's do ([`super::VideoSettings::steady`]).
//!
//! A scene change, a browser's tab switched or a window maximized, puts
//! most of a layer's tiles in the video at once. Coded as a change from the
//! layer's last picture, the other scene, at a bit rate the link lowered,
//! the encoder kept blocks of that old picture where it had no bits left
//! for them: a tablet showed black rectangles of the page left behind over
//! the video for a second. Such a picture goes as a key frame, which holds
//! nothing of the picture before.

use std::time::{Duration, Instant};

/// The share of a layer's tiles, as a divisor, that entering the video at
/// once makes a scene change: half. A film played on, a menu opened or a
/// window dragged adds far fewer tiles in one look; a scroll goes exactly,
/// by copies.
const SCENE_SHARE: usize = 2;

/// True if `entered` tiles of a layer of `total`, entering the video in
/// one look, are a scene change, whose picture goes as a key frame.
pub(super) fn scene_change(entered: usize, total: usize) -> bool {
    total > 0 && entered.saturating_mul(SCENE_SHARE) >= total
}

/// The least time between two key frames asked for scene changes of one
/// layer: a 2560 by 1600 key frame weighs some 100 to 400 KB, and 54 of them
/// in 10 minutes weighed on a Wi-Fi link. A scene change sooner goes as a
/// change from the picture before, its tiles refreshed whole.
pub(super) const SCENE_EVERY: Duration = Duration::from_millis(2500);

/// The scene changes of one steady layer: whether its next picture is asked
/// as a key frame, and when one last was.
#[derive(Debug, Default)]
pub(super) struct Scene {
    key: bool,
    last: Option<Instant>,
}

impl Scene {
    /// Looks at the mask `now_bits` that follows `before`, of `total` tiles,
    /// at `now`: a cut asks the next picture as a key frame, and is said.
    ///
    /// A cut is a scene change ([`scene_change`]) where at most half of the
    /// layer showed the video just before, not tiles that enter it again
    /// while a full-screen film plays, and [`SCENE_EVERY`] after the last.
    pub(super) fn look(
        &mut self,
        (now_bits, before): (&[u8], Option<&[u8]>),
        total: usize,
        now: Instant,
        program: &str,
    ) {
        let entered = entered(now_bits, before);
        if !scene_change(entered, total) {
            return;
        }
        let was: usize = before.map_or(0, |b| b.iter().map(|b| b.count_ones() as usize).sum());
        if scene_change(was, total) {
            return;
        }
        if self
            .last
            .is_some_and(|at| now.saturating_duration_since(at) < SCENE_EVERY)
        {
            say!(
                program,
                "a scene change: {entered} of {total} tiles entered the video at once, within {} ms of the last key frame for one; its next picture is no key frame",
                SCENE_EVERY.as_millis()
            );
            return;
        }
        (self.key, self.last) = (true, Some(now));
        say!(
            program,
            "a scene change: {entered} of {total} tiles entered the video at once; its next picture is a key frame"
        );
    }

    /// Asks the next picture as a key frame at `now` for a cut found by
    /// other means, as one window changed whole ([`crate::windows_map`]);
    /// false if one is asked already or was within [`SCENE_EVERY`].
    pub(super) fn ask(&mut self, now: Instant) -> bool {
        let recent = self
            .last
            .is_some_and(|at| now.saturating_duration_since(at) < SCENE_EVERY);
        if self.key || recent {
            return false;
        }
        (self.key, self.last) = (true, Some(now));
        true
    }

    /// True if the next picture is asked as a key frame, once.
    pub(super) fn take_key(&mut self) -> bool {
        std::mem::take(&mut self.key)
    }
}

/// Says a key frame of `bytes` that went, asked for a scene change or not.
pub(super) fn key_frame(program: &str, bytes: usize, scene: bool) {
    let why = if scene {
        "for a scene change"
    } else {
        "for the decoder"
    };
    say!(program, "a key frame of {bytes} bytes went, {why}");
}

/// The number of tiles set in `now` and not in `before`, two masks of the
/// same grid, a bit each; all of `now`'s when the grid differs.
pub(super) fn entered(now: &[u8], before: Option<&[u8]>) -> usize {
    let count = |bits: &[u8]| bits.iter().map(|b| b.count_ones() as usize).sum();
    match before {
        Some(before) if before.len() == now.len() => now
            .iter()
            .zip(before)
            .map(|(&n, &b)| (n & !b).count_ones() as usize)
            .sum(),
        _ => count(now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_of_a_layer_entering_at_once_is_a_scene_change() {
        // A tablet's 80 by 50 tiles: a tab switched, all of it.
        assert!(scene_change(3868, 4000));
        assert!(scene_change(2000, 4000));
        // A film in a window, a menu: not.
        assert!(!scene_change(1731, 4000));
        assert!(!scene_change(40, 4000));
        assert!(!scene_change(0, 0));
    }

    #[test]
    fn only_a_cut_seconds_after_the_last_asks_a_key_frame() {
        let start = Instant::now();
        let mut scene = Scene::default();
        // 64 tiles: all entered, from none.
        let (all, none) = ([0xffu8; 8], [0u8; 8]);
        scene.look((&all, Some(&none)), 64, start, "test");
        assert!(scene.take_key());
        assert!(!scene.take_key(), "once");
        // Tiles entering again while most of it shows: no cut.
        let most = [0xff, 0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0];
        scene.look((&all, Some(&most)), 64, start + SCENE_EVERY, "test");
        assert!(!scene.take_key());
        // A cut too soon after the last: none; later: one.
        let soon = start + SCENE_EVERY / 2;
        scene.look((&all, Some(&none)), 64, soon, "test");
        assert!(!scene.take_key());
        scene.look((&all, Some(&none)), 64, start + SCENE_EVERY, "test");
        assert!(scene.take_key());
    }

    #[test]
    fn the_tiles_that_entered_are_counted_bit_by_bit() {
        assert_eq!(entered(&[0b1111, 0b1], Some(&[0b0101, 0])), 3);
        assert_eq!(entered(&[0b1111, 0b1], None), 5);
        // Another grid: all of it entered.
        assert_eq!(entered(&[0b11], Some(&[0b11, 0])), 2);
        // Tiles leaving count for nothing.
        assert_eq!(entered(&[0], Some(&[0xff])), 0);
    }
}
