// SPDX-License-Identifier: AGPL-3.0-only
//! The figures of the last second a sender prints with `--stats`.

use std::time::{Duration, Instant};

/// Timings gathered over one second, for `--stats`.
#[derive(Default)]
pub struct Stats {
    pub frames: u32,
    /// Pictures of the screen that changed, where the sender records a
    /// screen: the frames sent are counted against them.
    pub changed: Option<u32>,
    /// Cursor updates sent apart from the pictures.
    pub cursor: u32,
    pub bytes: usize,
    /// From a picture's arrival to its sending, in microseconds: waiting
    /// for the link included.
    pub latency: Vec<u64>,
    /// The sender's own work on a frame, from reading the picture to
    /// sending the frame, in microseconds, where it measures it.
    pub work: Vec<u64>,
    /// Of that, reading, converting and coding the video layer's picture;
    /// and of that, converting and coding, where the encoder says.
    pub video: Vec<u64>,
    pub convert: Vec<u64>,
    pub code: Vec<u64>,
    /// From sending a frame to its acknowledgement, in microseconds; and
    /// the same of the frames that carried something, the frame delay of
    /// research on real-time video, said with its tail.
    pub round_trip: Vec<u64>,
    pub frame_delay: Vec<u64>,
    since: Option<Instant>,
}

impl Stats {
    /// Prints the last second's figures once a second has passed.
    pub fn report(&mut self, program: &str) {
        let since = *self.since.get_or_insert_with(Instant::now);
        if since.elapsed() < Duration::from_secs(1) {
            return;
        }
        let median = |v: &mut Vec<u64>| {
            v.sort_unstable();
            v.get(v.len() / 2).map_or(0.0, |&us| us as f64 / 1000.0)
        };
        let of = self
            .changed
            .map_or(String::new(), |n| format!(" of {n} changed"));
        // Where it is measured, what of the processing time is the
        // sender's own work, and of that the video's.
        let work = if self.work.is_empty() {
            String::new()
        } else {
            let video = if self.video.is_empty() {
                String::new()
            } else {
                let split = if self.code.is_empty() {
                    String::new()
                } else {
                    format!(
                        ": convert {:.1}, code {:.1}",
                        median(&mut self.convert),
                        median(&mut self.code)
                    )
                };
                format!(" (video {:.1} ms{split})", median(&mut self.video))
            };
            format!(", work p50 {:.1} ms{video}", median(&mut self.work))
        };
        let trip = median(&mut self.round_trip);
        say!(
            program, "{} frames/s{of}, {} cursor moves/s, {:.2} Mbit/s, processing p50 {:.1} ms{work}, round trip p50 {trip:.1} ms{}{}",
            self.frames,
            self.cursor,
            self.bytes as f64 * 8.0 / 1e6,
            median(&mut self.latency),
            tail(&self.round_trip),
            delay(&mut self.frame_delay),
        );
        *self = Stats {
            since: Some(Instant::now()),
            ..Stats::default()
        };
    }
}

/// The tail of `trips`, round trips in microseconds sorted: their 99th
/// percentile and the longest, which a median of mostly empty frames hides.
fn tail(trips: &[u64]) -> String {
    let Some(&last) = trips.last() else {
        return String::new();
    };
    let p99 = trips[((trips.len() - 1) as f64 * 0.99).round() as usize];
    format!(
        ", p99 {:.1}, max {:.1}",
        p99 as f64 / 1000.0,
        last as f64 / 1000.0
    )
}

/// The frame delay of `frames`, in microseconds: mean, tail and stalls,
/// for a sum over seconds; nothing without frames.
fn delay(frames: &mut [u64]) -> String {
    if frames.is_empty() {
        return String::new();
    }
    frames.sort_unstable();
    let at = |q: f64| frames[((frames.len() - 1) as f64 * q).round() as usize] as f64 / 1000.0;
    let mean = frames.iter().sum::<u64>() as f64 / frames.len() as f64 / 1000.0;
    let over = |ms: u64| frames.iter().filter(|&&us| us > ms * 1000).count();
    format!(
        "; frame delay mean {mean:.1} ms, p95 {:.1}, p99 {:.1}, over {} frames, {} over 100 ms, {} over 200 ms",
        at(0.95),
        at(0.99),
        frames.len(),
        over(100),
        over(200)
    )
}

#[cfg(test)]
mod tests {
    use super::{delay, tail};

    #[test]
    fn the_round_trip_is_said_with_its_tail() {
        assert_eq!(tail(&[]), "");
        let mut trips: Vec<u64> = (1..=200).map(|ms| ms * 100).collect();
        trips.push(480_000);
        assert_eq!(tail(&trips), ", p99 19.9, max 480.0");
    }

    #[test]
    fn the_frame_delay_is_said_with_its_tail() {
        assert_eq!(delay(&mut []), "");
        let mut frames: Vec<u64> = (1..=100).map(|ms| ms * 1000).collect();
        frames.push(250_000);
        assert_eq!(
            delay(&mut frames),
            "; frame delay mean 52.5 ms, p95 96.0, p99 100.0, over 101 frames, 1 over 100 ms, 1 over 200 ms"
        );
    }
}
