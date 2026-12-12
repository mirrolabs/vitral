// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: recorders that pause, come late in bursts, break
//! off and drift, against the clock, a millisecond at a time.

use super::*;

/// A sample's value says where it belongs on the recorder's count: never
/// zero, so that silence made up is told from sound.
fn value(pos: u64) -> f32 {
    1.0 + (pos % 997) as f32
}

/// A piece of sound, and the millisecond it is handed over.
pub(crate) struct Piece {
    pub(crate) arrives: u64,
    pub(crate) chunk: Chunk,
}

/// A recorder like WASAPI's loopback: pieces of 10 ms, each stamped with
/// the time of its first sample and handed over 1 to 4 ms after its last.
pub(crate) struct Recorder {
    pub(crate) start: Instant,
    pieces: Vec<Piece>,
}

const PIECE_MS: u64 = 10;
/// Samples a channel in a millisecond.
const PER_MS: u64 = RATE as u64 / 1000;

impl Recorder {
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
            pieces: Vec::new(),
        }
    }

    fn at(&self, ms: u64) -> Instant {
        self.start + Duration::from_millis(ms)
    }

    /// The pieces of the sound from `from` to `to` ms; the first says the
    /// recorder broke off before it, if `broke`.
    pub(crate) fn sound(&mut self, from: u64, to: u64, broke: bool) {
        for t in (from..to).step_by(PIECE_MS as usize) {
            let samples = (t * PER_MS..(t + PIECE_MS) * PER_MS)
                .flat_map(|p| [value(p); CHANNELS])
                .collect();
            let arrives = t + PIECE_MS + 1 + (t / 10 * 7) % 4;
            let chunk = Chunk {
                samples,
                at: self.at(t),
                discontinuity: broke && t == from,
            };
            self.pieces.push(Piece { arrives, chunk });
        }
    }

    /// The recorder hands nothing over from `from` for `ms` milliseconds,
    /// then all it held at once, as WASAPI's loopback does when the audio
    /// engine falls behind.
    pub(crate) fn stall(&mut self, from: u64, ms: u64) {
        for p in &mut self.pieces {
            if (from..from + ms).contains(&p.arrives) {
                p.arrives = from + ms;
            }
        }
    }

    /// The pieces, in the order they are handed over.
    pub(crate) fn pieces(mut self) -> Vec<Piece> {
        self.pieces.sort_by_key(|p| p.arrives);
        self.pieces
    }

    /// Runs a framer for `ms` milliseconds: the frames, each with the
    /// millisecond it went.
    pub(crate) fn run(self, framer: &mut Framer, ms: u64) -> Vec<(u64, Vec<f32>, Instant)> {
        let start = self.start;
        let mut pieces = self.pieces().into_iter().peekable();
        let mut out = Vec::new();
        for now in 0..ms {
            let clock = start + Duration::from_millis(now);
            while let Some(p) = pieces.next_if(|p| p.arrives <= now) {
                framer.push(p.chunk, clock);
            }
            while let Some((frame, at)) = framer.pop(clock) {
                out.push((now, frame, at));
            }
        }
        out
    }
}

/// Checks the frames go one each 10 ms, none later than the wait allows,
/// each sample sound in its place or silence: no stretch, no drift.
/// Returns the milliseconds that are silence.
fn steady(start: Instant, frames: &[(u64, Vec<f32>, Instant)], ms: u64) -> Vec<u64> {
    let mut silent = Vec::new();
    for (k, (went, frame, at)) in frames.iter().enumerate() {
        let k = k as u64;
        assert_eq!(*at, start + Duration::from_millis(k * 10), "frame {k}");
        // Its sound ends at (k + 1) * 10 ms; pieces come within 5 ms of
        // their end, and the frame waits a little more.
        let latest = (k + 1) * 10 + 5 + MAX_SLACK.as_millis() as u64;
        assert!(*went <= latest, "frame {k} went at {went} ms");
        for (i, s) in frame.iter().step_by(CHANNELS).enumerate() {
            let pos = k * FRAME as u64 + i as u64;
            if *s == 0.0 {
                silent.push(pos / PER_MS);
            } else {
                assert_eq!(*s, value(pos), "sample {pos} of frame {k}");
            }
        }
    }
    let sent = frames.len() as u64;
    assert!(sent * 10 + 30 >= ms, "{sent} frames in {ms} ms");
    silent.dedup();
    silent
}

#[test]
fn a_steady_recorder_makes_its_frames_as_they_come_and_fills_none() {
    let mut rec = Recorder::new();
    rec.sound(0, 2000, false);
    let start = rec.start;
    let mut framer = Framer::default();
    let frames = rec.run(&mut framer, 2000);
    assert!(steady(start, &frames, 2000).is_empty());
    assert_eq!(framer.stats, Stats::default());
    assert_eq!(framer.wait(), Duration::from_millis(5) + SLACK);
    // Each went as soon as its last piece came: 1 to 4 ms after its end.
    for (k, (went, ..)) in frames.iter().enumerate() {
        assert!((1..=4).contains(&(went - (k as u64 + 1) * 10)), "frame {k}");
    }
}

#[test]
fn pauses_of_the_recorder_are_silence_on_time() {
    // The recorder's times are exact: a pause is told from them alone, if
    // it does not say it broke off.
    for (gap, broke) in [(15, true), (40, true), (90, true), (15, false), (90, false)] {
        let mut rec = Recorder::new();
        rec.sound(0, 500, false);
        rec.sound(500 + gap, 1000, broke);
        let start = rec.start;
        let mut framer = Framer::default();
        let frames = rec.run(&mut framer, 1000);
        let silent = steady(start, &frames, 1000);
        // Silence exactly where nothing was recorded, and sound again from
        // the first sample after.
        let want: Vec<u64> = (500..500 + gap).collect();
        assert_eq!(silent, want, "a pause of {gap} ms");
        assert_eq!(framer.stats.late, 0);
        assert!(framer.stats.filled >= 1, "{:?}", framer.stats);
        // Filled one frame after they usually come: the wait did not grow.
        assert_eq!(framer.slack(), SLACK);
    }
}

#[test]
fn sound_late_for_frames_that_went_is_dropped_and_the_wait_grows() {
    for stall in [15, 40, 90] {
        let mut rec = Recorder::new();
        rec.sound(0, 1500, false);
        rec.stall(505, stall);
        let start = rec.start;
        let mut framer = Framer::default();
        let frames = rec.run(&mut framer, 1500);
        let silent = steady(start, &frames, 1500);
        // Silence only for frames due during the stall.
        assert!(silent.iter().all(|ms| (500..500 + stall).contains(ms)));
        if stall > 15 {
            assert!(framer.stats.late > 0, "{stall} ms: {:?}", framer.stats);
            assert!(!silent.is_empty());
            assert!(framer.wait() > Duration::from_millis(5) + SLACK);
        } else {
            assert_eq!(framer.stats, Stats::default(), "covered by the wait");
            assert_eq!(framer.wait(), Duration::from_millis(5) + SLACK);
        }
        assert!(framer.wait() <= MAX_WAIT);
    }
}

#[test]
fn a_recorder_late_now_and_then_loses_sound_once_then_never() {
    // As a recorder's thread on a busy computer: every 300 ms it hands
    // nothing over for 25 ms, then all it held. The wait grows after the
    // first, and covers the others.
    let mut rec = Recorder::new();
    rec.sound(0, 10_000, false);
    for at in (305..10_000).step_by(300) {
        rec.stall(at, 25);
    }
    let start = rec.start;
    let mut framer = Framer::default();
    let frames = rec.run(&mut framer, 10_000);
    let silent = steady(start, &frames, 10_000);
    assert!(
        silent.iter().all(|ms| (300..330).contains(ms)),
        "{silent:?}"
    );
    assert!(framer.stats.late <= FRAME as u64, "{:?}", framer.stats);
}

#[test]
fn the_wait_that_grew_shrinks_back_while_all_comes_in_time() {
    let mut rec = Recorder::new();
    rec.sound(0, 30_000, false);
    rec.stall(505, 40);
    let mut framer = Framer::default();
    rec.run(&mut framer, 30_000);
    assert_eq!(framer.wait(), Duration::from_millis(5) + SLACK);
}

#[test]
fn a_recorder_that_hands_over_long_pieces_is_waited_for() {
    // Pieces of 25 ms, each 2 ms after its end: a frame comes up to 22 ms
    // after its end. The framer learns it once, and fills none after.
    let start = Instant::now();
    let mut framer = Framer::default();
    let piece = FRAME as u64 * 5 / 2;
    let mut sent = 0;
    for now in 0..5000u64 {
        let clock = start + Duration::from_millis(now);
        if now % 25 == 2 && now > 25 {
            let from = (now - 27) * PER_MS;
            framer.push(
                Chunk {
                    samples: (from..from + piece)
                        .flat_map(|p| [value(p); CHANNELS])
                        .collect(),
                    at: start + Duration::from_millis(now - 27),
                    discontinuity: false,
                },
                clock,
            );
        }
        while let Some((frame, _)) = framer.pop(clock) {
            assert!(sent < 3 || frame.iter().all(|s| *s != 0.0), "frame {sent}");
            sent += 1;
        }
    }
    assert!(framer.stats.filled <= 1, "{:?}", framer.stats);
    assert!(framer.stats.late <= FRAME as u64, "{:?}", framer.stats);
    assert_eq!(framer.wait(), Duration::from_millis(23) + SLACK);
}

#[test]
fn a_break_the_recorder_says_starts_where_its_time_says() {
    let mut rec = Recorder::new();
    rec.sound(0, 300, false);
    // 5 ms missing: within the tolerance, but the recorder says so.
    rec.sound(305, 600, true);
    let start = rec.start;
    let mut framer = Framer::default();
    let frames = rec.run(&mut framer, 600);
    assert_eq!(steady(start, &frames, 600), (300..305).collect::<Vec<_>>());
    assert_eq!(framer.stats.placed, 1);
}

#[test]
fn a_recorder_whose_clock_drifts_is_followed_without_a_break() {
    // Its count runs 0.1 % slow against the clock: 60 ms in a minute.
    let start = Instant::now();
    let mut framer = Framer::default();
    let (mut pos, mut sent) = (0u64, 0u64);
    for piece in 0..6000u64 {
        let at = start + Duration::from_micros(piece * 10_010);
        let samples = (pos..pos + FRAME as u64)
            .flat_map(|p| [value(p); CHANNELS])
            .collect();
        pos += FRAME as u64;
        let now = at + Duration::from_millis(12);
        framer.push(
            Chunk {
                samples,
                at,
                discontinuity: false,
            },
            now,
        );
        while let Some((frame, _)) = framer.pop(now) {
            assert!(frame.iter().all(|s| *s != 0.0), "frame {sent}");
            sent += 1;
        }
    }
    assert_eq!(sent, 6000);
    assert_eq!(framer.stats, Stats::default());
    assert!(framer.tolerance() < Duration::from_millis(4));
}

#[test]
fn a_recorder_stamped_on_reading_jitters_but_is_followed() {
    // Stamped as read, less its length, as when the recorder gives no
    // time: up to 4 ms off, which the count smooths.
    let start = Instant::now();
    let mut framer = Framer::default();
    let mut sent = 0;
    for piece in 0..500u64 {
        let now = start + Duration::from_millis(piece * 10 + 10 + (piece * 7) % 5);
        let chunk = Chunk {
            samples: vec![0.5; FRAME * CHANNELS],
            at: now - Duration::from_millis(10),
            discontinuity: false,
        };
        framer.push(chunk, now);
        while let Some((frame, _)) = framer.pop(now) {
            assert!(frame.iter().all(|s| *s == 0.5));
            sent += 1;
        }
    }
    assert_eq!(sent, 500);
    assert_eq!(framer.stats, Stats::default());
    assert!(framer.tolerance() > Duration::from_millis(4));
}

#[test]
fn pieces_of_any_length_make_whole_frames() {
    let start = Instant::now();
    let mut framer = Framer::default();
    let piece = |from: u64, ms: u64| Chunk {
        samples: (from * PER_MS..(from + ms) * PER_MS)
            .flat_map(|p| [value(p); CHANNELS])
            .collect(),
        at: start + Duration::from_millis(from),
        discontinuity: false,
    };
    let now = start + Duration::from_millis(8);
    framer.push(piece(0, 7), now);
    assert!(framer.pop(now).is_none());
    assert!(framer.due_in(now).unwrap() > Duration::ZERO);
    let now = start + Duration::from_millis(15);
    framer.push(piece(7, 7), now);
    let (frame, at) = framer.pop(now).unwrap();
    assert_eq!((frame.len(), at), (FRAME * CHANNELS, start));
    assert_eq!(frame[2 * 479], value(479));
    assert!(framer.pop(now).is_none());
    // Nothing more comes: the rest goes with silence once the wait is past:
    // as long as the first frame took to come (5 ms, counted to the next
    // millisecond), and one frame.
    assert_eq!(framer.wait(), Duration::from_millis(6) + SLACK);
    let due = start + Duration::from_millis(20) + framer.wait();
    assert!(framer.due_in(due - Duration::from_millis(1)) > Some(Duration::ZERO));
    assert_eq!(framer.due_in(due), Some(Duration::ZERO));
    let (frame, at) = framer.pop(due).unwrap();
    assert_eq!(at, start + Duration::from_millis(10));
    assert_eq!(frame[0], value(480));
    assert_eq!(frame[2 * 400], 0.0);
    assert_eq!(framer.stats.filled, 1);
}
