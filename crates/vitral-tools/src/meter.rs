// SPDX-License-Identifier: AGPL-3.0-only
//! What vitral-demo reports: frames, bytes, skipped frames and round trips,
//! for each second and for the whole run.

use std::time::{Duration, Instant};

use crate::scene::Scenario;

/// Frames, bytes and round trips: over the last second, printed once a
/// second, and over the whole run, printed at the end.
pub struct Meter {
    second_start: Instant,
    second_frames: u32,
    second_bytes: u64,
    second_skipped: u32,
    second_rtts: Vec<u64>,
    started: Instant,
    pub sent: u64,
    bytes: u64,
    skipped: u64,
    rtts: Vec<u64>,
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter {
    pub fn new() -> Self {
        Self {
            second_start: Instant::now(),
            second_frames: 0,
            second_bytes: 0,
            second_skipped: 0,
            second_rtts: Vec::new(),
            started: Instant::now(),
            sent: 0,
            bytes: 0,
            skipped: 0,
            rtts: Vec::new(),
        }
    }

    pub fn frame(&mut self, bytes: u64) {
        self.second_frames += 1;
        self.second_bytes += bytes;
        self.sent += 1;
        self.bytes += bytes;
    }

    pub fn skip(&mut self) {
        self.second_skipped += 1;
        self.skipped += 1;
    }

    pub fn round_trip(&mut self, us: u64) {
        self.second_rtts.push(us);
        self.rtts.push(us);
    }

    /// Prints the last second's figures once a second has passed.
    pub fn report_second(&mut self, scenario: Scenario) {
        if self.second_start.elapsed() < Duration::from_secs(1) {
            return;
        }
        let secs = self.second_start.elapsed().as_secs_f64();
        let rtts = &mut self.second_rtts;
        rtts.sort_unstable();
        let pct = |p: f64| {
            rtts.get(((rtts.len() as f64 - 1.0) * p) as usize)
                .map_or(0.0, |us| *us as f64 / 1000.0)
        };
        eprintln!(
            "vitral-demo: {:<11} {:>3} fps {:>8.2} Mbit/s  round trip p50 {:>6.2} ms  p95 {:>6.2} ms  skipped {:>3}",
            scenario.to_string(),
            (f64::from(self.second_frames) / secs).round(),
            self.second_bytes as f64 * 8.0 / secs / 1e6,
            pct(0.5),
            pct(0.95),
            self.second_skipped,
        );
        self.second_start = Instant::now();
        (self.second_frames, self.second_bytes, self.second_skipped) = (0, 0, 0);
        self.second_rtts.clear();
    }

    /// Prints the figures of the whole run.
    pub fn report_total(&mut self) {
        self.rtts.sort_unstable();
        let p50 = self
            .rtts
            .get(self.rtts.len().saturating_sub(1) / 2)
            .map_or(0.0, |us| *us as f64 / 1000.0);
        let secs = self.started.elapsed().as_secs_f64().max(1e-6);
        eprintln!(
            "vitral-demo: total {} frames, {:.1} fps, {:.2} Mbit/s, round trip p50 {p50:.2} ms, {} skipped",
            self.sent,
            self.sent as f64 / secs,
            self.bytes as f64 * 8.0 / secs / 1e6,
            self.skipped,
        );
    }
}
