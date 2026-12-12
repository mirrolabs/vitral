// SPDX-License-Identifier: AGPL-3.0-only
//! A Wi-Fi link with jitter, played through a simulation of the page's pipeline.
//!
//! The pipeline is the browser receiver's:
//!
//! 1. The link side hands each packet to the decoder, whose sound reaches the
//!    worklet a decoding time later.
//! 2. The sound card calls the worklet in bursts of [`CALLBACK_MS`], as a phone's
//!    does; the worklet reports what it holds after each burst, and the report
//!    reaches the link side [`REPORT_MS`] later. The link side adds the sound given
//!    to the decoder that the worklet has not taken yet (`www/audio.js`).
//! 3. The link side's concealment timer fires late by a timer slop.
//!
//! The link loses no packet and keeps them in order. Packets take 4 to 10 ms; every
//! 2 to 6 seconds a spike holds them for 20 to 60 ms, and every 15 to 45 seconds a
//! stall holds them for 100 to 200 ms, after which the packets held arrive in a
//! burst. Measured over 10 minutes with the decoder at 6 ms and the timer 4 ms late,
//! concealment with 4 ms left (no [`PAGE_LAG_MS`]) and [`MAX_CONCEALED`] at 6 ran dry
//! 21 to 23 times, for 1 to 1.5 s of silence, and concealed 30 to 34 packets.

use super::*;

const REPORT_MS: f64 = 1.0;
const CALLBACK_MS: f64 = 10.0;
const TICK_MS: f64 = 0.5;
/// The in-flight credit the page gives at most (`www/audio.js`).
const IN_FLIGHT_MOST_MS: f64 = 30.0;
/// The worklet's constants (`www/audio-worklet.js`).
const EXCESS_MS: f64 = 40.0;
const DRIFT_MS: f64 = 12.0;
const CATCHUP_RATE: f64 = 1.015;

/// A pipeline: the decoder's latency and the timer's lateness, in ms.
#[derive(Clone, Copy)]
struct Pipeline {
    decode_ms: f64,
    timer_slop_ms: f64,
}

const QUICK: Pipeline = Pipeline {
    decode_ms: 3.0,
    timer_slop_ms: 2.0,
};
/// A worker busy with pictures: its decoder and timers are late.
const BUSY: Pipeline = Pipeline {
    decode_ms: 6.0,
    timer_slop_ms: 4.0,
};

/// A xorshift generator, so that every run sees the same link.
struct Rng(u64);

impl Rng {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let unit = (self.0 >> 11) as f64 / (1u64 << 53) as f64;
        low + (high - low) * unit
    }
}

/// The arrival time, in ms, of each 10 ms packet of `seconds` over Wi-Fi.
fn wifi(seconds: u32, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    let end = f64::from(seconds) * 1000.0;
    // Periods in which nothing arrives, each ending with a burst.
    let mut holds = Vec::new();
    let mut spike = rng.between(2000.0, 6000.0);
    let mut stall = rng.between(15_000.0, 45_000.0);
    while spike < end || stall < end {
        if spike < stall {
            holds.push((spike, spike + rng.between(20.0, 60.0)));
            spike += rng.between(2000.0, 6000.0);
        } else {
            holds.push((stall, stall + rng.between(100.0, 200.0)));
            stall += rng.between(15_000.0, 45_000.0);
        }
    }
    let mut last: f64 = 0.0;
    (0..seconds * 100)
        .map(|seq| {
            let mut at = f64::from(seq) * 10.0 + rng.between(4.0, 10.0);
            if let Some(&(_, until)) = holds
                .iter()
                .find(|(from, until)| (*from..*until).contains(&at))
            {
                at = until;
            }
            last = at.max(last + 0.1);
            last
        })
        .collect()
}

/// The page's worklet, at the scale of whole callbacks.
#[derive(Default)]
struct Worklet {
    held: f64,
    /// Sound received since the stream started, in ms.
    taken: f64,
    playing: bool,
    ran_dry: bool,
    started: bool,
    dropped_ms: f64,
    /// Silence played while sound was awaited, in ms.
    cut_ms: f64,
    underruns: u32,
    held_sum: f64,
    callbacks: u32,
}

impl Worklet {
    fn callback(&mut self, target: f64) {
        if !self.playing && self.held >= target {
            (self.playing, self.started) = (true, true);
        }
        if self.playing && self.held > target + EXCESS_MS {
            self.dropped_ms += self.held - target;
            self.held = target;
        }
        let rate = if self.playing && self.held > target + DRIFT_MS {
            CATCHUP_RATE
        } else {
            1.0
        };
        let need = CALLBACK_MS * rate;
        if self.started {
            self.held_sum += self.held;
            self.callbacks += 1;
        }
        if !self.playing {
            self.cut_ms += if self.started { CALLBACK_MS } else { 0.0 };
        } else if self.held >= need {
            self.held -= need;
        } else {
            self.cut_ms += (need - self.held) / rate;
            (self.held, self.playing, self.ran_dry) = (0.0, false, true);
            self.underruns += 1;
        }
    }
}

/// What a run measured.
#[derive(Debug)]
struct Run {
    underruns: u32,
    /// Silence played while sound was awaited, in ms.
    cut_ms: f64,
    concealed: u64,
    /// Packets that came after their concealment.
    late_dropped: u32,
    /// Sound the worklet dropped past the buffer, in ms.
    dropped_ms: f64,
    /// The mean sound the worklet held at its callbacks, in ms.
    mean_held_ms: f64,
}

/// A report of the worklet on its way: when it arrives, what it holds, whether
/// it plays and ran dry, and the sound it took.
type Report = (f64, f64, bool, bool, f64);

/// Plays packets arriving at `arrivals` through `pipeline`.
fn play(arrivals: &[f64], pipeline: Pipeline) -> Run {
    let mut jitter = Jitter::new(10_000, PAGE_LAG_MS);
    let mut worklet = Worklet::default();
    let mut decoding: Vec<f64> = Vec::new();
    let mut reports: Vec<Report> = Vec::new();
    let mut timer: Option<f64> = None;
    let (mut given, mut late_dropped) = (0.0, 0);
    let (mut next, mut now, mut callback_at) = (0, 0.0, 3.3);
    let end = arrivals.last().copied().unwrap_or(0.0);
    let arm = |jitter: &Jitter, now: f64| {
        let late = pipeline.timer_slop_ms;
        jitter.due_in(now).map(|due| now + due.ceil() + late)
    };
    while now < end {
        now += TICK_MS;
        while next < arrivals.len() && arrivals[next] <= now {
            let seq = next as u32;
            let plan = jitter.packet(seq, u64::from(seq) * 10_000, 100, now);
            for _ in 0..plan.conceal + u32::from(plan.decode) {
                decoding.push(now + pipeline.decode_ms);
                given += 10.0;
            }
            late_dropped += u32::from(!plan.decode);
            next += 1;
            timer = arm(&jitter, now);
        }
        if timer.is_some_and(|at| at <= now) {
            if jitter.deadline(now) {
                decoding.push(now + pipeline.decode_ms);
                given += 10.0;
            }
            timer = arm(&jitter, now);
        }
        let decoded = decoding.iter().filter(|at| **at <= now).count() as f64 * 10.0;
        decoding.retain(|at| *at > now);
        (worklet.held, worklet.taken) = (worklet.held + decoded, worklet.taken + decoded);
        if callback_at <= now {
            callback_at += CALLBACK_MS;
            worklet.callback(jitter.target_ms());
            let ran_dry = std::mem::take(&mut worklet.ran_dry);
            let (held, playing, taken) = (worklet.held, worklet.playing, worklet.taken);
            reports.push((now + REPORT_MS, held, playing, ran_dry, taken));
        }
        while reports.first().is_some_and(|r| r.0 <= now) {
            let (_, held, playing, ran_dry, taken) = reports.remove(0);
            let in_flight = (given - taken).clamp(0.0, IN_FLIGHT_MOST_MS);
            jitter.heard(held + in_flight, playing, ran_dry, now);
            timer = arm(&jitter, now);
        }
    }
    Run {
        underruns: worklet.underruns,
        cut_ms: worklet.cut_ms,
        concealed: jitter.stats.concealed,
        late_dropped,
        dropped_ms: worklet.dropped_ms,
        mean_held_ms: worklet.held_sum / f64::from(worklet.callbacks.max(1)),
    }
}

#[test]
fn wifi_stalls_without_loss_are_concealed_and_never_run_the_player_dry() {
    for (name, pipeline) in [("quick", QUICK), ("busy", BUSY)] {
        for seed in [0x5eed_0001, 0x5eed_0002, 0x5eed_0003] {
            let run = play(&wifi(600, seed), pipeline);
            eprintln!("{name} pipeline, seed {seed:x}: {run:?}");
            assert_eq!(run.underruns, 0, "{run:?}");
            assert_eq!(run.cut_ms, 0.0, "{run:?}");
            assert_eq!(run.dropped_ms, 0.0, "{run:?}");
            // Each stall of 100 to 200 ms is concealed past the buffer of 85 ms.
            assert!(run.concealed < 200, "{run:?}");
            assert!(run.mean_held_ms < 100.0, "{run:?}");
        }
    }
}

#[test]
fn a_steady_link_keeps_the_least_buffer_through_the_pipeline() {
    let arrivals: Vec<f64> = (0..6000).map(|seq| f64::from(seq) * 10.0 + 6.0).collect();
    for pipeline in [QUICK, BUSY] {
        let run = play(&arrivals, pipeline);
        assert_eq!(
            (run.underruns, run.concealed, run.late_dropped),
            (0, 0, 0),
            "{run:?}"
        );
        assert!(run.mean_held_ms <= 30.0, "{run:?}");
    }
}
