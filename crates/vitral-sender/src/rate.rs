// SPDX-License-Identifier: AGPL-3.0-only
//! How many bytes a frame to one receiver may carry, so that no queue
//! builds on the way, measured on frames sent and acknowledged.
//!
//! Each frame that carried something tells, by its round trip beyond the
//! shortest of the last ten seconds, how long it queued: against the time
//! between two frames, how much of the link it used. Smoothed over 200 ms,
//! that moves the rate by LEDBAT's law (RFC 6817) with a target of one
//! frame: up or down, in proportion to how far it is from the target, as
//! TCP Vegas (1994) and LEDBAT keep a queue short by its delay. One frame
//! over the target takes 15 % off the next; three in a row, a queue, set
//! the rate below what arrives, so that the queue drains in 200 ms, as in
//! Pudica (Wang et al., NSDI 2024). Losses are not taken for a queue: a
//! Wi-Fi loses packets at random, and what is acknowledged says what
//! arrives. The rate sets what a frame carries: exact updates go in bands
//! of its size.
//!
//! A frame after which nothing waited to go tells only that the source sent
//! little, not that the link had room: it may lower the rate, never raise
//! it, as a sample taken while the sender was limited by what it had to
//! send is marked in BBR (Cardwell et al., 2016). The rate is kept as such,
//! no capacity of the link is estimated: each frame's utilisation moves it.
//!
//! The screens of a receiver with several share its link's rate
//! ([`Shared`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

mod shared;
pub use shared::Shared;

/// How much of its distance to the target the rate moves at once, as a
/// share of itself, and the share of what arrives a draining rate keeps.
const GAIN: f64 = 0.25;
const UNDER: f64 = 0.85;
/// What one frame over 1 takes off the next.
const FALLBACK: f64 = 0.15;
/// Frames over 1 in a row that make a queue, and the time it drains in.
const QUEUE_FRAMES: u32 = 3;
const DRAIN: Duration = Duration::from_millis(200);
/// How long the utilisation is smoothed over, and the shortest round trip
/// remembered.
const SMOOTH: Duration = Duration::from_millis(200);
const SHORTEST_OVER: Duration = Duration::from_secs(10);
/// The rate's bounds and its start, in bytes a second: 1.5 to 400 Mbit/s,
/// from 30.
const LEAST: f64 = 1.5e6 / 8.0;
const MOST: f64 = 400e6 / 8.0;
const START: f64 = 30e6 / 8.0;

/// A frame acknowledged: its bytes, and whether nothing waited to go after
/// it.
#[derive(Debug, Clone, Copy)]
pub struct Sent {
    pub bytes: usize,
    pub limited: bool,
}

/// One receiver's rate.
#[derive(Debug)]
pub struct Rate {
    /// Bytes a second.
    rate: f64,
    /// Round trips of the last [`SHORTEST_OVER`], for their shortest.
    trips: VecDeque<(Instant, u64)>,
    /// Utilisations of the last [`SMOOTH`].
    recent: VecDeque<(Instant, f64)>,
    /// Frames over 1 in a row; whether the next frame falls back; since
    /// when a queue drains, and the bytes acknowledged since.
    over: u32,
    fallback: bool,
    draining: Option<(Instant, usize)>,
    /// When the rate last changed: a frame sent before it says nothing of
    /// the new rate, and changes it no further.
    changed: Option<Instant>,
}

impl Default for Rate {
    fn default() -> Self {
        Self {
            rate: START,
            trips: VecDeque::new(),
            recent: VecDeque::new(),
            over: 0,
            fallback: false,
            draining: None,
            changed: None,
        }
    }
}

impl Rate {
    /// The bytes a second frames may carry now.
    pub fn bytes_per_second(&self) -> f64 {
        self.rate
    }

    /// The bytes the next frame may carry, at `fps` frames a second.
    pub fn frame_budget(&self, fps: u32) -> usize {
        let budget = self.rate / f64::from(fps.max(1));
        let budget = if self.fallback {
            budget * (1.0 - FALLBACK)
        } else {
            budget
        };
        budget as usize
    }

    /// A frame of `bytes` that carried something was acknowledged at `now`
    /// after `trip_us`, at `fps` frames a second, with `in_flight` bytes
    /// still on their way; `limited` if nothing waited to go after it.
    pub fn acked(&mut self, now: Instant, trip_us: u64, sent: Sent, fps: u32, in_flight: usize) {
        let Sent { bytes, limited } = sent;
        self.fallback = false;
        // A frame larger than a frame's share of the rate, a whole frame
        // (`screen/serve/pace/whole.rs`), takes longer than a frame's
        // interval to send at the rate: that time is its interval, and only
        // what it waited beyond it is a queue. Its round trip holds that
        // time too, so it does not count for the shortest round trip, which
        // whole frames alone would otherwise raise to theirs.
        let frame_us = 1e6 / f64::from(fps.max(1));
        let own_us = bytes as f64 / self.rate * 1e6;
        if own_us <= frame_us || self.trips.is_empty() {
            while self
                .trips
                .front()
                .is_some_and(|&(at, _)| now.saturating_duration_since(at) > SHORTEST_OVER)
            {
                self.trips.pop_front();
            }
            self.trips.push_back((now, trip_us));
        }
        let shortest = self.trips.iter().map(|&(_, t)| t).min().unwrap_or(trip_us);
        let interval_us = frame_us.max(own_us);
        let used = trip_us.saturating_sub(shortest) as f64 / interval_us;
        if let Some((_, acked)) = &mut self.draining {
            *acked += bytes;
        }
        if used > 1.0 {
            self.over += 1;
            self.fallback = true;
            if self.over >= QUEUE_FRAMES {
                self.drain(now, in_flight);
            }
            return;
        }
        self.over = 0;
        if let Some(arriving) = self.arriving(now) {
            // The queue is gone: the rate is what arrived meanwhile.
            self.draining = None;
            self.rate = arriving.clamp(LEAST, MOST);
            self.recent.clear();
            return;
        }
        let sent_at = now.checked_sub(Duration::from_micros(trip_us));
        let before_change = matches!((sent_at, self.changed), (Some(s), Some(c)) if s < c);
        if before_change || (limited && used <= 1.0) {
            return;
        }
        while self
            .recent
            .front()
            .is_some_and(|&(at, _)| now.saturating_duration_since(at) > SMOOTH)
        {
            self.recent.pop_front();
        }
        self.recent.push_back((now, used));
        let smoothed = self.recent.iter().map(|&(_, u)| u).sum::<f64>() / self.recent.len() as f64;
        self.changed = Some(now);
        // LEDBAT's law (RFC 6817), with a target of one frame: the rate moves
        // in proportion to how far the queuing delay is from it, up or down.
        let off = (1.0 - smoothed).clamp(-1.0, 1.0);
        self.rate = (self.rate * (1.0 + GAIN * off)).clamp(LEAST, MOST);
    }

    /// A queue: the rate goes under what arrives, by what it takes to
    /// drain `in_flight` bytes within [`DRAIN`].
    fn drain(&mut self, now: Instant, in_flight: usize) {
        let arriving = self.arriving(now).unwrap_or(self.rate);
        let drain = in_flight as f64 / DRAIN.as_secs_f64();
        self.rate = (UNDER * arriving - drain).clamp(LEAST, MOST);
        self.draining.get_or_insert((now, 0));
        self.changed = Some(now);
    }

    /// The bytes a second that arrived since a queue began to drain.
    fn arriving(&self, now: Instant) -> Option<f64> {
        let (since, acked) = self.draining?;
        let secs = now.saturating_duration_since(since).as_secs_f64();
        (secs > 0.0).then(|| acked as f64 / secs)
    }
}

#[cfg(test)]
mod tests;
