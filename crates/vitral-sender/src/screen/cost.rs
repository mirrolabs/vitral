// SPDX-License-Identifier: AGPL-3.0-only
//! What a receiver's lossless frames cost over the last second, and how
//! long they waited for the link, which decide whether an area that changes
//! like a video is worth a video layer.
//!
//! Video costs exactness: synthetic pictures (an animation of blocks, a
//! page with effects, a menu) turn to smears and ghosts in a video encoder,
//! and some cost as much losslessly as a film does, for each pixel. So the
//! kind of picture does not decide alone: an area goes as video only when
//! its pictures are not flat colours and the link cannot carry them
//! exactly. That is when they cost more than any link Vitral serves carries
//! with room to spare ([`MUST_ENCODE`]: a film at full screen), or when
//! frames have been waiting for the link ([`BEHIND`]: Wi-Fi that falls
//! short). An animation the link carries stays exact, however it looks.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How far back frames are counted.
const WINDOW: Duration = Duration::from_secs(1);
/// The bytes a lossless update must cost for each pixel it updated, in
/// thousandths, for its pictures not to be flat colours: half a byte of the
/// four a pixel has, where flat colours cost a tenth of one or less.
const NATURAL: u64 = 500;
/// The least the lossless frames must cost a second, in bytes, for a video
/// layer to be worth its encoder: about 4 Mbit/s.
const WORTH_ENCODING: u64 = 4_000_000 / 8;
/// Above this a second, in bytes, lossless frames go as video whatever the
/// link: about 100 Mbit/s, a film at full screen or a large one.
const MUST_ENCODE: u64 = 100_000_000 / 8;
/// The middle wait of the frames sent over the last second, from their
/// first change to their sending, at which the link no longer carries them
/// as they come: a few pictures' time.
const BEHIND: Duration = Duration::from_millis(50);
/// The middle wait at which large updates go smaller, as Zstandard, still
/// exact: before the link falls [`BEHIND`].
const SQUEEZE: Duration = Duration::from_millis(20);
/// The fewest frames whose waits are counted.
const MIN_FRAMES: usize = 8;

/// A frame sent: when, its bytes, the pixels its lossless updates covered,
/// and how long its oldest change waited.
type Sent = (Instant, u64, u64, Duration);

/// The frames sent over the last second, with their totals.
#[derive(Default)]
pub struct Cost {
    sent: VecDeque<Sent>,
    bytes: u64,
    pixels: u64,
}

impl Cost {
    /// A frame of `bytes` went at `at`, updating `pixels` losslessly, its
    /// oldest change having waited `waited`.
    pub fn add(&mut self, at: Instant, bytes: usize, pixels: u64, waited: Duration) {
        let bytes = bytes as u64;
        self.sent.push_back((at, bytes, pixels, waited));
        self.bytes += bytes;
        self.pixels += pixels;
    }

    /// Forgets frames older than a second before `now`.
    fn forget(&mut self, now: Instant) {
        while let Some(&(at, bytes, pixels, _)) = self.sent.front() {
            if now.saturating_duration_since(at) <= WINDOW {
                break;
            }
            self.bytes -= bytes;
            self.pixels -= pixels;
            self.sent.pop_front();
        }
    }

    /// The middle wait of the frames of the last second, if enough went.
    fn middle_wait(&self) -> Option<Duration> {
        if self.sent.len() < MIN_FRAMES {
            return None;
        }
        let mut waits: Vec<Duration> = self.sent.iter().map(|s| s.3).collect();
        waits.sort_unstable();
        Some(waits[waits.len() / 2])
    }

    /// True if frames have been waiting for the link.
    fn behind(&self) -> bool {
        self.middle_wait().is_some_and(|w| w >= BEHIND)
    }

    /// True if frames have begun to wait for the link: large updates are
    /// then worth their smallest exact form.
    pub fn squeezed(&mut self, now: Instant) -> bool {
        self.forget(now);
        self.middle_wait().is_some_and(|w| w >= SQUEEZE)
    }

    /// True if what changes is not flat colours, and the link cannot carry
    /// it exactly.
    pub fn worth_video(&mut self, now: Instant) -> bool {
        self.forget(now);
        let natural = self.bytes * 1000 >= self.pixels * NATURAL;
        let costly = self.bytes >= WORTH_ENCODING;
        natural && costly && (self.bytes >= MUST_ENCODE || self.behind())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: Duration = Duration::from_millis(5);

    fn send(
        cost: &mut Cost,
        start: Instant,
        (count, every): (u64, u64),
        bytes: usize,
        pixels: u64,
        waited: Duration,
    ) {
        for i in 0..count {
            cost.add(
                start + Duration::from_millis(i * every),
                bytes,
                pixels,
                waited,
            );
        }
    }

    #[test]
    fn flat_colours_stay_exact() {
        let start = Instant::now();
        let mut cost = Cost::default();
        // Blocks of flat colours over 1216 by 672 pixels, 60 times a second,
        // even over a link that falls behind.
        send(
            &mut cost,
            start,
            (60, 16),
            110_000,
            1216 * 672,
            Duration::from_millis(200),
        );
        assert!(!cost.worth_video(start + Duration::from_millis(960)));
    }

    #[test]
    fn an_animation_the_link_carries_stays_exact() {
        let start = Instant::now();
        let mut cost = Cost::default();
        // Translucent blocks over a gradient, some 80 000 of their pixels
        // changing 60 times a second: over a byte a pixel, as much as a
        // film, some 44 Mbit/s.
        send(&mut cost, start, (60, 16), 92_000, 80_000, SOON);
        assert!(!cost.worth_video(start + Duration::from_millis(960)));
        // The same over Wi-Fi that cannot carry it: frames wait.
        let mut slow = Cost::default();
        send(
            &mut slow,
            start,
            (20, 50),
            92_000,
            80_000,
            Duration::from_millis(120),
        );
        assert!(slow.worth_video(start + Duration::from_millis(960)));
    }

    #[test]
    fn a_film_at_full_screen_goes_as_video() {
        let start = Instant::now();
        let mut cost = Cost::default();
        // 1920 by 1080 at a byte and a half a pixel, 30 times a second,
        // over a link fast enough to send it.
        send(&mut cost, start, (30, 33), 3_100_000, 1920 * 1080, SOON);
        assert!(cost.worth_video(start + Duration::from_millis(990)));
        // A second later, nothing sent: no longer.
        assert!(!cost.worth_video(start + Duration::from_secs(3)));
    }

    #[test]
    fn frames_that_begin_to_wait_go_smaller_before_going_as_video() {
        let start = Instant::now();
        let mut fast = Cost::default();
        send(&mut fast, start, (30, 33), 92_000, 80_000, SOON);
        assert!(!fast.squeezed(start + Duration::from_millis(990)));
        let mut crowded = Cost::default();
        send(
            &mut crowded,
            start,
            (30, 33),
            92_000,
            80_000,
            Duration::from_millis(30),
        );
        assert!(crowded.squeezed(start + Duration::from_millis(990)));
        assert!(!crowded.worth_video(start + Duration::from_millis(990)));
    }

    #[test]
    fn a_small_natural_animation_needs_no_encoder() {
        let start = Instant::now();
        let mut small = Cost::default();
        send(
            &mut small,
            start,
            (30, 33),
            8_000,
            64 * 64,
            Duration::from_millis(120),
        );
        assert!(!small.worth_video(start + Duration::from_millis(990)));
    }
}
