// SPDX-License-Identifier: AGPL-3.0-only
//! What a receiver plays of the stream the hub makes, before and after the
//! steady clock: recorders that pause and stall ([`Recorder`]), cut into
//! frames, sent over a link of 5 ms and played through the receivers' own
//! buffer ([`Jitter`]) by a player at the sound card's pace.

use std::time::{Duration, Instant};

use vitral_receiver_core::jitter::{Jitter, Stats, NATIVE_LAG_MS};

use crate::frames::tests::{Piece, Recorder};
use crate::frames::{duration, Chunk, Framer};
use crate::{CHANNELS, FRAME, FRAME_US, RATE};

/// The link, one way.
const LINK_MS: u64 = 5;
/// How late the timer that conceals a packet fires: later than the native
/// receiver's thread does, as late as a page's timer, which browsers make wait
/// 4 ms at least.
const TIMER_LATE_MS: f64 = 5.0;
/// Each pattern runs this long, with a pause or a stall every half second.
const RUN_MS: u64 = 10_000;
const EVERY_MS: u64 = 500;

/// A packet: the millisecond it went, and when it was captured.
type Sent = (u64, u64);

/// What the hub did before: a frame as soon as the recorder handed its
/// sound over, the time following the count within 20 ms; silence only
/// after 100 ms without any.
fn before(pieces: Vec<Piece>, start: Instant, ms: u64) -> Vec<Sent> {
    let frame = FRAME * CHANNELS;
    let (mut held, mut first, mut heard) = (Vec::<f32>::new(), None::<Instant>, 0);
    let mut pieces = pieces.into_iter().peekable();
    let mut sent = Vec::new();
    for now in 0..ms {
        let clock = start + Duration::from_millis(now);
        let mut came = Vec::new();
        while let Some(p) = pieces.next_if(|p| p.arrives <= now) {
            came.push(p.chunk);
            heard = now;
        }
        let next_at = |first: Option<Instant>, held: usize| first.map(|f| f + duration(held));
        if now - heard >= 100 {
            let quiet = clock - Duration::from_millis(100);
            let at = next_at(first, held.len()).map_or(quiet, |n| n.max(quiet));
            let samples = vec![0.0; RATE as usize / 10 * CHANNELS];
            came.push(Chunk {
                samples,
                at,
                discontinuity: false,
            });
            heard = now;
        }
        for chunk in came {
            let follows = next_at(first, held.len()).is_some_and(|n| {
                let off = n.max(chunk.at) - n.min(chunk.at);
                off <= Duration::from_millis(20)
            });
            if !follows || chunk.discontinuity {
                held.clear();
                first = Some(chunk.at);
            }
            held.extend(chunk.samples);
        }
        while held.len() >= frame {
            let Some(at) = first else { break };
            held.drain(..frame);
            first = Some(at + Duration::from_micros(u64::from(FRAME_US)));
            sent.push((now, at.saturating_duration_since(start).as_micros() as u64));
        }
    }
    sent
}

/// What the hub does now: a frame each 10 ms ([`Framer`]).
fn steady(recorder: Recorder, ms: u64) -> Vec<Sent> {
    let start = recorder.start;
    let mut framer = Framer::default();
    recorder
        .run(&mut framer, ms)
        .into_iter()
        .map(|(went, _, at)| (went, at.duration_since(start).as_micros() as u64))
        .collect()
}

/// Plays `sent` as the native receiver does: the buffer decides, with no lag
/// between a concealment and its sound in the player; the player plays a
/// millisecond each millisecond and says what it holds every 10 ms, and a
/// timer conceals the next packet when it is due, a little late. Returns
/// what the buffer counted, and how long it ended.
fn play(sent: &[Sent]) -> (Stats, f64) {
    let mut jitter = Jitter::new(FRAME_US, NATIVE_LAG_MS);
    let (mut held, mut playing, mut ran_dry) = (0.0f64, false, false);
    let (mut timer, mut next) = (None::<f64>, 0);
    for now in 0..RUN_MS {
        let t = now as f64;
        if playing {
            held -= 1.0;
            if held <= 0.0 {
                (held, playing, ran_dry) = (0.0, false, !jitter.silent());
            }
        } else if held >= jitter.target_ms() {
            playing = true;
        }
        if playing && held > jitter.target_ms() + 40.0 {
            held = jitter.target_ms();
        }
        let mut rearm = false;
        while let Some(&(_, captured_us)) = sent.get(next).filter(|p| p.0 + LINK_MS <= now) {
            let plan = jitter.packet(next as u32, captured_us, 100, t);
            held += jitter.frame_ms() * f64::from(plan.conceal + u32::from(plan.decode));
            (next, rearm) = (next + 1, true);
        }
        if now % 10 == 0 {
            jitter.heard(held, playing, std::mem::take(&mut ran_dry), t);
            rearm = true;
        }
        if timer.is_some_and(|at| t >= at) {
            if jitter.deadline(t) {
                held += jitter.frame_ms();
            }
            rearm = true;
        }
        if rearm {
            timer = jitter.due_in(t).map(|d| t + d.ceil() + TIMER_LATE_MS);
        }
    }
    (jitter.stats, jitter.target_ms())
}

/// A recorder that pauses for `gap` ms every half second: nothing is
/// played then, and it hands nothing over.
fn pauses(gap: u64) -> Recorder {
    let mut recorder = Recorder::new();
    for from in (0..RUN_MS).step_by(EVERY_MS as usize) {
        let pause = if from == 0 { 0 } else { gap };
        recorder.sound(from + pause, from + EVERY_MS, false);
    }
    recorder
}

/// A recorder that stalls for `gap` ms every half second, then hands over
/// at once what it held.
fn stalls(gap: u64) -> Recorder {
    let mut recorder = Recorder::new();
    recorder.sound(0, RUN_MS, false);
    for from in (EVERY_MS..RUN_MS).step_by(EVERY_MS as usize) {
        recorder.stall(from + 5, gap);
    }
    recorder
}

#[test]
fn a_recorder_that_pauses_or_stalls_plays_without_a_cut() {
    let (mut cuts_before, mut cuts_after) = (0, 0);
    for gap in [15, 40, 90] {
        for (what, recorder) in [
            ("pauses", pauses as fn(u64) -> Recorder),
            ("stalls", stalls),
        ] {
            let old = recorder(gap);
            let start = old.start;
            let (was, was_buffer) = play(&before(old.pieces(), start, RUN_MS));
            let sent = steady(recorder(gap), RUN_MS);
            let (now, buffer) = play(&sent);
            eprintln!(
                "{what} of {gap} ms every {EVERY_MS} ms, over {} s: before {} packets, \
                 {} concealed, {} came late, {} underruns, buffer {was_buffer:.0} ms; \
                 after {} packets, {} concealed, {} came late, {} underruns, buffer {buffer:.0} ms",
                RUN_MS / 1000,
                was.packets,
                was.concealed,
                was.late,
                was.underruns,
                now.packets,
                now.concealed,
                now.late,
                now.underruns,
            );
            cuts_before += was.concealed + was.underruns;
            // One packet each 10 ms, none missing, nothing concealed. The
            // player never runs dry on pauses. After a stall the sender's wait
            // grows to cover the next, and frames held back that long may make
            // the player run dry once or twice, until its buffer grows too.
            assert!(now.packets + 2 >= RUN_MS / 10, "{what} {gap}: {now:?}");
            assert_eq!((now.lost, now.concealed), (0, 0), "{what} {gap}: {now:?}");
            let adapting = if what == "stalls" { 2 } else { 0 };
            assert!(now.underruns <= adapting, "{what} {gap}: {now:?}");
            cuts_after += now.concealed + now.underruns;
            for w in sent.windows(2) {
                assert_eq!(w[1].1 - w[0].1, u64::from(FRAME_US), "{what} {gap}");
            }
        }
    }
    assert!(
        cuts_before > 3 * cuts_after,
        "{cuts_before} cuts before, {cuts_after} after"
    );
}
