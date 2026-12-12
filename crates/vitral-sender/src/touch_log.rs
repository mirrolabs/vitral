// SPDX-License-Identifier: AGPL-3.0-only
//! What the log says of the fingers a desktop is given through its own
//! interfaces (GNOME's remote desktop, KWin's fake input), as vitral-windows
//! says of the fingers it plays: every [`SUMMARY_EVERY`] while fingers are
//! used, one line that counts the fingers that touched and lifted, the
//! moves, the moves merged into a later move of the same finger, the
//! messages the desktop took and those it refused; how often the device
//! sent a finger's moves; how long a finger's message took from the link
//! to the desktop, at the median and the 95th percentile; and how many
//! messages, at most, reached the desktop while one waited, its backlog.
//!
//! Each message costs a few comparisons and two numbers kept; the numbers
//! are sorted once, for the summary.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use vitral_proto::touch;

/// How often the summary is said, while fingers are used.
pub const SUMMARY_EVERY: Duration = Duration::from_secs(10);
/// The most timings kept between two summaries: about four minutes of
/// moves at 120 a second, far more than ten seconds bring.
const MOST_SAMPLES: usize = 4096;
/// How many of the last messages sent are remembered, to count those that
/// went while another waited.
const RECENT: usize = 64;

/// What happened since the last summary.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counts {
    downs: u32,
    ups: u32,
    cancels: u32,
    moves: u32,
    /// Moves left out for a later move of the same finger.
    merged: u32,
    sent: u32,
    failed: u32,
    /// The most messages sent while one waited.
    waiting: u32,
}

/// The log of the fingers given to a desktop.
#[derive(Debug, Default)]
pub struct TouchLog {
    /// When the counts began, if anything happened since.
    since: Option<Instant>,
    counts: Counts,
    /// From the link to the desktop, in microseconds.
    delays: Vec<u32>,
    /// Between two moves of a finger, as the link brought them, in
    /// microseconds.
    gaps: Vec<u32>,
    /// When each finger touching was last heard of, by the receiver's id.
    last: Vec<(u32, Instant)>,
    /// When the last messages reached the desktop.
    recent: VecDeque<Instant>,
}

impl TouchLog {
    /// The receiver's finger `id` did `phase`; the link brought it at
    /// `heard`.
    pub fn heard(&mut self, id: u32, phase: u8, heard: Instant) {
        self.since.get_or_insert(heard);
        let c = &mut self.counts;
        match phase {
            touch::DOWN => c.downs += 1,
            touch::MOVE => c.moves += 1,
            touch::UP => c.ups += 1,
            _ => c.cancels += 1,
        }
        let known = self.last.iter().position(|(f, _)| *f == id);
        match (phase, known) {
            (touch::MOVE, Some(i)) => {
                let gap = heard.saturating_duration_since(self.last[i].1);
                push(&mut self.gaps, gap);
                self.last[i].1 = heard;
            }
            (touch::DOWN | touch::MOVE, None) if self.last.len() < 16 => {
                self.last.push((id, heard));
            }
            (touch::UP, Some(i)) => {
                self.last.swap_remove(i);
            }
            (touch::CANCEL, _) => self.last.clear(),
            _ => {}
        }
    }

    /// `n` moves were left out for a later move of the same finger.
    pub fn merged(&mut self, n: usize) {
        self.counts.merged = self.counts.merged.saturating_add(n as u32);
    }

    /// A message the link brought at `heard` reached the desktop at `now`,
    /// or was refused (`ok` false).
    pub fn sent(&mut self, heard: Instant, now: Instant, ok: bool) {
        self.since.get_or_insert(heard);
        if !ok {
            self.counts.failed += 1;
            return;
        }
        self.counts.sent += 1;
        push(&mut self.delays, now.saturating_duration_since(heard));
        let waiting = self.recent.iter().filter(|&&t| t > heard).count() as u32;
        self.counts.waiting = self.counts.waiting.max(waiting);
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(now);
    }

    /// How long until the summary is due; `None` while nothing happened.
    pub fn due(&self, now: Instant) -> Option<Duration> {
        self.since
            .map(|t| (t + SUMMARY_EVERY).saturating_duration_since(now))
    }

    /// The summary, if it is due at `now`; the counts start again.
    pub fn tick(&mut self, now: Instant) -> Option<String> {
        let took = now.saturating_duration_since(self.since?);
        if took < SUMMARY_EVERY {
            return None;
        }
        let c = self.counts;
        let every = match percentile(&mut self.gaps, 0.5) {
            Some(gap) => format!(" (one every {})", ms(gap)),
            None => String::new(),
        };
        let delays = match (
            percentile(&mut self.delays, 0.5),
            percentile(&mut self.delays, 0.95),
            percentile(&mut self.delays, 1.0),
        ) {
            (Some(p50), Some(p95), Some(most)) => format!(
                "; from the link to the desktop {} at the median, {} at 95 %, {} at most",
                ms(p50),
                ms(p95),
                ms(most)
            ),
            _ => String::new(),
        };
        let line = format!(
            "touch: in {:.1} s: {} fingers down ({} ups, {} taken back), {} moves{every}, \
             {} merged into a later one; {} injected, {} failed{delays}; {} waiting at most",
            took.as_secs_f64(),
            c.downs,
            c.ups,
            c.cancels,
            c.moves,
            c.merged,
            c.sent,
            c.failed,
            c.waiting,
        );
        self.counts = Counts::default();
        self.since = None;
        self.delays.clear();
        self.gaps.clear();
        Some(line)
    }
}

/// Keeps `d`, in microseconds, unless enough are kept.
fn push(samples: &mut Vec<u32>, d: Duration) {
    if samples.len() < MOST_SAMPLES {
        samples.push(u32::try_from(d.as_micros()).unwrap_or(u32::MAX));
    }
}

/// The value below which a share `q` of `samples` lies; sorts them.
fn percentile(samples: &mut [u32], q: f64) -> Option<u32> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_unstable();
    let rank = (samples.len() as f64 * q).ceil() as usize;
    Some(samples[rank.clamp(1, samples.len()) - 1])
}

/// Microseconds as milliseconds, for the log.
fn ms(us: u32) -> String {
    format!("{:.1} ms", f64::from(us) / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_is_summed_up_once_ten_seconds_passed() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut log = TouchLog::default();
        assert_eq!(log.due(t0), None);
        log.heard(7, touch::DOWN, at(0));
        log.sent(at(0), at(1), true);
        for i in 1..=10 {
            log.heard(7, touch::MOVE, at(16 * i));
            log.sent(at(16 * i), at(16 * i + 2), true);
        }
        log.heard(7, touch::UP, at(200));
        log.sent(at(200), at(201), false);
        assert_eq!(log.due(at(5000)), Some(Duration::from_secs(5)));
        assert_eq!(log.tick(at(9999)), None);
        let line = log.tick(at(10_000)).unwrap();
        assert_eq!(
            line,
            "touch: in 10.0 s: 1 fingers down (1 ups, 0 taken back), 10 moves \
             (one every 16.0 ms), 0 merged into a later one; 11 injected, 1 failed; \
             from the link to the desktop 2.0 ms at the median, 2.0 ms at 95 %, \
             2.0 ms at most; 0 waiting at most"
        );
        // Counted again from nothing.
        assert_eq!(log.due(at(10_000)), None);
        assert_eq!(log.tick(at(30_000)), None);
    }

    #[test]
    fn messages_sent_while_one_waited_are_its_backlog() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut log = TouchLog::default();
        // Four moves heard 4 ms apart, all sent together at 20 ms.
        for i in 0..4 {
            log.heard(1, touch::MOVE, at(4 * i));
        }
        for i in 0..4 {
            log.sent(at(4 * i), at(20), true);
        }
        log.merged(2);
        let line = log.tick(at(10_000)).unwrap();
        assert!(line.contains("2 merged"), "{line}");
        assert!(line.contains("12.0 ms at the median"), "{line}");
        assert!(line.contains("20.0 ms at most"), "{line}");
        assert!(line.ends_with("; 3 waiting at most"), "{line}");
    }

    #[test]
    fn percentiles_of_few_and_of_none() {
        assert_eq!(percentile(&mut [], 0.5), None);
        assert_eq!(percentile(&mut [5], 0.95), Some(5));
        let mut v: Vec<u32> = (1..=100).rev().collect();
        assert_eq!(percentile(&mut v, 0.5), Some(50));
        assert_eq!(percentile(&mut v, 0.95), Some(95));
        assert_eq!(percentile(&mut v, 1.0), Some(100));
    }
}
