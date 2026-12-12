// SPDX-License-Identifier: AGPL-3.0-only
//! How many frames may wait for their acknowledgement: enough for the
//! pictures a second the screen can change in, over the link's round trip.
//!
//! A fixed number caps the pace at that number over the round trip: three
//! frames over a Wi-Fi link of 90 ms make at most 33 a second. The window
//! here covers `fps` frames a second over the shortest round trip of the
//! last seconds, plus one, never fewer than asked (`--max-in-flight`) nor
//! more than [`MOST`], or [`FILM_MOST`] while a video shows. The shortest,
//! not the usual, round trip: when the link is crowded, frames wait in
//! queues and round trips grow, and a window that grew with them would only
//! queue more; the shortest stays what the link takes when it is free.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How far back round trips are kept.
const KEPT: Duration = Duration::from_secs(10);
/// The most frames ever in flight: at 60 a second, what waits in queues
/// stays under 100 ms however crowded the link.
pub const MOST: u64 = 6;

/// The round trips of the last seconds.
#[derive(Debug, Default)]
pub struct Window {
    trips: VecDeque<(Instant, u64)>,
    /// The fewest frames a crowded link may have in flight
    /// ([`Self::set_least`]); 0 counts as 1.
    least: u64,
    /// A video shows on the receiver ([`Self::set_film`]).
    film: bool,
}

impl Window {
    /// Takes in the round trip of a frame acknowledged now, in microseconds.
    pub fn record(&mut self, round_trip_us: u64) {
        self.record_at(Instant::now(), round_trip_us);
    }

    fn record_at(&mut self, now: Instant, round_trip_us: u64) {
        while self
            .trips
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) > KEPT)
        {
            self.trips.pop_front();
        }
        self.trips.push_back((now, round_trip_us));
    }

    /// The shortest round trip kept, in microseconds.
    pub fn shortest(&self) -> Option<u64> {
        self.trips.iter().map(|&(_, us)| us).min()
    }

    /// The median of the last five round trips kept, in microseconds: what
    /// [`Self::crowding`] and [`Self::bitrate_scale`] compare with the
    /// shortest.
    pub fn recent_median(&self) -> Option<u64> {
        let mut recent: Vec<u64> = self.trips.iter().rev().take(5).map(|&(_, us)| us).collect();
        recent.sort_unstable();
        recent.get(recent.len() / 2).copied()
    }

    /// How many frames may be in flight for `fps` pictures a second, with
    /// `asked` as the least; 0 asked means no flow control.
    pub fn frames(&self, fps: u32, asked: u64) -> u64 {
        if asked == 0 {
            return 0;
        }
        let Some(trip) = self.shortest() else {
            return asked;
        };
        // While a video shows, the pictures of `FILM_US` at least.
        let (trip, most) = if self.film {
            (trip.max(FILM_US), FILM_MOST)
        } else {
            (trip, MOST)
        };
        let covered = (u64::from(fps) * trip).div_ceil(1_000_000) + 1;
        covered.clamp(asked, most.max(asked))
    }

    /// Like [`Self::frames`], but throttles in-flight frames down when recent
    /// round trips show queue buildup relative to the uncongested baseline, so
    /// delayed frames merge at the sender instead of filling Wi-Fi queues.
    pub fn allowed_frames(&self, fps: u32, asked: u64) -> u64 {
        let base_window = self.frames(fps, asked);
        if base_window == 0 {
            return 0;
        }
        let scale = self.crowding();
        if self.film && scale <= 0.5 {
            base_window.min(FILM_LEAST.max(asked))
        } else if scale <= 0.25 {
            base_window.min(self.least.max(1))
        } else if scale <= 0.5 {
            base_window.min(2)
        } else {
            base_window
        }
    }

    /// Says whether a video shows on the receiver. Its frames then go on
    /// through a late acknowledgement: the window covers [`FILM_US`] of
    /// pictures, and a crowded link keeps [`FILM_LEAST`] frames in flight,
    /// or what was asked if that is more. The bytes in flight keep their
    /// own limit, and the video's bit rate follows the round trips
    /// ([`Self::bitrate_scale`]), so a crowded link gets fewer bytes, not
    /// fewer pictures.
    pub fn set_film(&mut self, film: bool) {
        self.film = film;
    }

    /// Lets `least` frames be in flight however crowded the link, within
    /// [`Self::frames`]. A steady screen's link takes 2. With one, each
    /// frame waited a whole round trip, 79 to 121 ms, while a Wi-Fi link's
    /// round trip rose for a moment: some 10 frames a second. The bytes in
    /// flight keep their own limit.
    pub fn set_least(&mut self, least: u64) {
        self.least = least;
    }

    /// Suggested video bitrate multiplier (`0.25..=`[`FASTEST`]) based on
    /// recent round-trip crowding relative to the uncongested baseline:
    /// above 1 over a link that is fast and steady, such as a network cable.
    pub fn bitrate_scale(&self) -> f64 {
        self.fast_scale()
            .unwrap_or_else(|| self.scale_after(CALM_US))
    }

    /// How crowded the link is, as a share of the frames it carries well
    /// (`0.25..=1`): a round trip `QUEUED_US` longer than its shortest
    /// already counts. Frames then wait at the sender, merged, and large
    /// updates go in their smallest exact form, rather than in queues on
    /// the way: the video's bit rate, which a receiver busy with the video
    /// would otherwise lower, follows [`Self::bitrate_scale`] instead.
    pub fn crowding(&self) -> f64 {
        self.scale_after(QUEUED_US)
    }

    /// The share for round trips up to `calm_us` longer than the shortest
    /// (and half as long again), lower in steps beyond it. Floors the baseline
    /// at [`MIN_BASE_US`] so ultra-low-latency links (e.g. 3 ms USB idle RTT)
    /// do not misread normal hardware video decode latency (~16–24 ms) as
    /// network congestion.
    fn scale_after(&self, calm_us: u64) -> f64 {
        let Some(base) = self.shortest() else {
            return 1.0;
        };
        if self.trips.len() < 3 {
            return 1.0;
        }
        let base = base.max(MIN_BASE_US);
        let Some(median) = self.recent_median() else {
            return 1.0;
        };
        if median <= base.saturating_mul(3) / 2 + calm_us {
            1.0
        } else if median <= base.saturating_mul(2) + calm_us * 5 / 3 {
            0.75
        } else if median <= base.saturating_mul(3) + calm_us * 8 / 3 {
            0.5
        } else {
            0.25
        }
    }
}

/// Minimum baseline round trip (microseconds) used by [`Window::scale_after`]
/// so 3 ms USB links retain headroom for hardware video decode without
/// falsely triggering crowding or stop-and-wait throttling.
const MIN_BASE_US: u64 = 6_000;

/// How much longer than the link's shortest a round trip may take, in
/// microseconds, before the link is taken for crowded. A receiver busy with
/// a video answers later than it does while the screen is still: a tablet's
/// round trips went from 6 ms to 23 to 30 ms while video flowed at 4 to 13
/// Mbit/s over a free Wi-Fi link, and at 15 ms here the video's bit rate
/// was lowered to 0.75 of its own, then raised again, a few times a minute,
/// its text blurred each time. A crowded link takes 60 ms and more.
const CALM_US: u64 = 30_000;
/// How much longer than the link's shortest a round trip may take, in
/// microseconds, before frames are held at the sender ([`Window::crowding`]).
/// With [`CALM_US`] here too, frames were no longer held at 33 to 45 ms: a
/// scroll that ended sent megabytes at once, and the tablet heard nothing
/// for 7 s.
const QUEUED_US: u64 = 15_000;

/// The time whose pictures may be in flight while a video shows, in
/// microseconds. A phone on Wi-Fi acknowledged within 20 ms as a rule and
/// within 90 to 230 ms every few seconds: with the 3 frames its round trip
/// allowed, each late acknowledgement held a film's frames for 120 to
/// 185 ms, and its 50 pictures a second fell to 36. A receiver that plays a
/// film through a buffer covers pauses of the link up to 150 ms
/// (`vitral-web`'s `film`): with the pictures of 100 ms in flight, a film
/// of 60 pictures a second lost those of the last 50 ms of each such pause.
pub const FILM_US: u64 = 150_000;
/// The most frames in flight while a video shows: the pictures of
/// [`FILM_US`] at 60 a second, and one more. The bytes in flight keep their
/// own limit.
pub const FILM_MOST: u64 = 10;
/// The fewest frames a crowded link has in flight while a video shows. A
/// receiver busy decoding answers later than its link carries: with 2, a
/// phone's round trips of 43 to 71 ms held a film at 30 pictures a second.
pub const FILM_LEAST: u64 = 3;

/// The most the video bit rate grows over a fast, steady link.
pub const FASTEST: f64 = 2.0;
/// Round trips of the last frames counted to call a link fast.
const FAST_COUNT: usize = 10;

impl Window {
    /// Over a link whose last [`FAST_COUNT`] round trips were all short and
    /// close together (a cable, or Wi-Fi at its best), how much the video
    /// may grow: [`FASTEST`] under 4 ms; `None` otherwise. Wi-Fi answers an
    /// empty frame within 4 to 8 ms while the screen is still, yet the
    /// first pictures of a menu at half as many bits again crowded it.
    fn fast_scale(&self) -> Option<f64> {
        if self.trips.len() < FAST_COUNT {
            return None;
        }
        let recent = self.trips.iter().rev().take(FAST_COUNT).map(|&(_, us)| us);
        let (low, high) = recent.fold((u64::MAX, 0), |(l, h), us| (l.min(us), h.max(us)));
        let steady = high - low <= 3_000;
        match high {
            _ if !steady => None,
            0..=4_000 => Some(FASTEST),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_covers_the_round_trip() {
        let mut w = Window::default();
        assert_eq!(w.frames(60, 3), 3, "no round trip yet");
        w.record(60_000);
        // 60 a second over 60 ms is 3.6 frames: 4, and one more.
        assert_eq!(w.frames(60, 3), 5);
        assert_eq!(w.frames(120, 3), MOST);
        assert_eq!(w.frames(60, 0), 0, "flow control off");
    }

    #[test]
    fn a_fast_link_keeps_what_was_asked() {
        let mut w = Window::default();
        w.record(3_000);
        assert_eq!(w.frames(60, 3), 3);
    }

    #[test]
    fn crowding_does_not_widen_the_window() {
        let mut w = Window::default();
        let start = Instant::now();
        w.record_at(start, 40_000);
        // Queues fill and round trips grow: the shortest still rules.
        for i in 1..20 {
            w.record_at(start + Duration::from_millis(100 * i), 400_000);
        }
        assert_eq!(w.frames(60, 3), 4);
        // Once the short one is old, the window follows the link as it is.
        w.record_at(start + Duration::from_secs(11), 400_000);
        assert_eq!(w.frames(60, 3), MOST);
    }

    #[test]
    fn bitrate_scale_drops_under_congestion_and_recovers() {
        let mut w = Window::default();
        assert_eq!(w.bitrate_scale(), 1.0);
        let start = Instant::now();
        for i in 0..5 {
            w.record_at(start + Duration::from_millis(20 * i), 10_000);
        }
        assert_eq!(w.bitrate_scale(), 1.0);
        for i in 5..10 {
            w.record_at(start + Duration::from_millis(20 * i), 150_000);
        }
        assert_eq!(w.bitrate_scale(), 0.25);
        for i in 10..15 {
            w.record_at(start + Duration::from_millis(20 * i), 12_000);
        }
        assert_eq!(w.bitrate_scale(), 1.0);
    }

    #[test]
    fn frames_are_held_at_the_sender_before_the_video_is_lowered() {
        let mut w = Window::default();
        let start = Instant::now();
        for i in 0..5 {
            w.record_at(start + Duration::from_millis(20 * i), 6_000);
        }
        // 45 ms after 6 ms: the video keeps its bit rate, but frames are
        // held two at a time and large updates squeezed.
        for i in 5..10 {
            w.record_at(start + Duration::from_millis(20 * i), 45_000);
        }
        assert!(w.bitrate_scale() >= 0.75);
        assert_eq!(w.crowding(), 0.5);
        assert_eq!(w.allowed_frames(60, 3), 2);
    }

    #[test]
    fn a_receiver_busy_with_video_is_not_a_crowded_link() {
        let mut w = Window::default();
        let start = Instant::now();
        // Still: 6 ms; with video, 23 to 30 ms, as a tablet answered.
        for i in 0..5 {
            w.record_at(start + Duration::from_millis(20 * i), 6_000);
        }
        for (i, trip) in [23_000, 26_000, 30_000, 25_000, 28_000]
            .into_iter()
            .enumerate()
        {
            w.record_at(start + Duration::from_millis(100 + 20 * i as u64), trip);
        }
        assert_eq!(w.bitrate_scale(), 1.0);
        // A crowded link, at 70 ms and more, still lowers it.
        for i in 0..5 {
            w.record_at(start + Duration::from_millis(300 + 20 * i), 70_000);
        }
        assert!(w.bitrate_scale() < 1.0);
    }

    #[test]
    fn allowed_frames_throttles_under_congestion_and_recovers() {
        let mut w = Window::default();
        let start = Instant::now();
        for i in 0..5 {
            w.record_at(start + Duration::from_millis(10 * i), 15_000);
        }
        assert_eq!(w.allowed_frames(120, 3), 3);
        for i in 5..10 {
            w.record_at(start + Duration::from_millis(10 * i), 200_000);
        }
        assert_eq!(w.allowed_frames(120, 3), 1);
        // A steady screen's link: two at least, within the window.
        w.set_least(2);
        assert_eq!(w.allowed_frames(120, 3), 2);
        w.set_least(0);
        for i in 10..15 {
            w.record_at(start + Duration::from_millis(10 * i), 15_000);
        }
        assert_eq!(w.allowed_frames(120, 3), 3);
        assert_eq!(w.allowed_frames(120, 0), 0);
    }

    #[test]
    fn a_film_goes_on_through_a_late_acknowledgement() {
        let mut w = Window::default();
        let start = Instant::now();
        // A phone on Wi-Fi: 10 to 20 ms.
        for i in 0..5 {
            w.record_at(start + Duration::from_millis(20 * i), 10_000 + 2_000 * i);
        }
        assert_eq!(w.allowed_frames(60, 3), 3);
        w.set_film(true);
        // 150 ms of pictures at 50 a second, and one more.
        assert_eq!(w.allowed_frames(50, 3), 9);
        assert_eq!(w.allowed_frames(30, 3), 6);
        assert_eq!(w.allowed_frames(60, 3), FILM_MOST);
        assert_eq!(w.allowed_frames(120, 3), FILM_MOST);
        assert_eq!(w.allowed_frames(60, 0), 0, "flow control off");
        // The receiver answers late while it decodes, or the link is
        // crowded: three still go, and the bytes in flight keep their limit.
        for i in 5..10 {
            w.record_at(start + Duration::from_millis(20 * i), 60_000);
        }
        assert_eq!(w.crowding(), 0.5);
        assert_eq!(w.allowed_frames(50, 3), 3);
        for i in 10..15 {
            w.record_at(start + Duration::from_millis(20 * i), 200_000);
        }
        assert_eq!(w.crowding(), 0.25);
        assert_eq!(w.allowed_frames(50, 3), 3);
        assert_eq!(w.allowed_frames(50, 4), 4);
        // The film ended: held as any other screen.
        w.set_film(false);
        assert_eq!(w.allowed_frames(50, 3), 1);
    }

    #[test]
    fn a_fast_steady_link_raises_the_video_and_a_crowded_one_lowers_it() {
        let start = Instant::now();
        let mut cable = Window::default();
        for i in 0..12 {
            cable.record_at(start + Duration::from_millis(i * 16), 1_500 + (i % 3) * 400);
        }
        assert_eq!(cable.bitrate_scale(), FASTEST);
        let mut wifi = Window::default();
        for i in 0..12 {
            wifi.record_at(
                start + Duration::from_millis(i * 16),
                5_000 + (i % 2) * 2_000,
            );
        }
        // Wi-Fi at its best: not raised.
        assert_eq!(wifi.bitrate_scale(), 1.0);
        // Jitter: not steady, not raised.
        let mut jittery = Window::default();
        for i in 0..12 {
            jittery.record_at(
                start + Duration::from_millis(i * 16),
                3_000 + (i % 2) * 9_000,
            );
        }
        assert_eq!(jittery.bitrate_scale(), 1.0);
        // The cable crowded: back down.
        for i in 12..20 {
            cable.record_at(start + Duration::from_millis(i * 16), 60_000);
        }
        assert!(cable.bitrate_scale() < 1.0);
    }
}
