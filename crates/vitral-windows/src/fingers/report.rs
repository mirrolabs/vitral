// SPDX-License-Identifier: AGPL-3.0-only
//! What the log says of the fingers played: each contact, when it touched
//! and lifted, how long, in how many frames, where, and on which monitor;
//! each frame Windows refused, with its error code (`GetLastError`); and,
//! every [`SUMMARY_EVERY`] while fingers are used, how many touched, how
//! many were played whole, how many were lost. At most [`MOST_LINES`]
//! lines of contacts and refusals in that time: the summary counts those
//! left out.

use std::time::{Duration, Instant};

use vitral_proto::touch;

use super::{Contact, Finger, Phase};
use crate::input::Area;

/// How often the summary is said, while fingers are used.
pub const SUMMARY_EVERY: Duration = Duration::from_secs(10);
/// The most lines of contacts and refusals between two summaries.
pub const MOST_LINES: u32 = 40;
const PREFIX: &str = "vitral-windows: touch:";

/// What happened since the last summary.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counts {
    /// Fingers down and up the receiver sent.
    downs: u32,
    ups: u32,
    /// Contacts played whole, down to up.
    played: u32,
    /// Contacts the receiver took back (cancelled).
    cancelled: u32,
    /// Contacts lost to a frame Windows refused.
    lost: u32,
    frames: u32,
    refused: u32,
    /// Frames played again after Windows said they came too soon.
    retried: u32,
    /// Moves, ups and cancels of fingers not touching.
    strays: u32,
}

/// The log of the fingers played.
pub struct Report {
    start: Instant,
    /// When the counts began, if anything happened since.
    since: Option<Instant>,
    counts: Counts,
    said: u32,
    left_out: u32,
    monitor: String,
    area: Option<Area>,
    lines: Vec<String>,
}

impl Report {
    pub fn new(now: Instant) -> Self {
        Self {
            start: now,
            since: None,
            counts: Counts::default(),
            said: 0,
            left_out: 0,
            monitor: String::new(),
            area: None,
            lines: Vec::new(),
        }
    }

    /// The monitor fingers touch now.
    pub fn shown(&mut self, name: &str, area: Area) {
        if self.monitor != name {
            name.clone_into(&mut self.monitor);
        }
        self.area = Some(area);
    }

    pub fn take_lines(&mut self) -> Vec<String> {
        std::mem::take(&mut self.lines)
    }

    /// The receiver sent a finger doing `phase` at `now`.
    pub fn heard(&mut self, phase: u8, now: Instant) {
        self.since.get_or_insert(now);
        match phase {
            touch::DOWN => self.counts.downs += 1,
            touch::UP => self.counts.ups += 1,
            _ => {}
        }
    }

    pub fn played(&mut self) {
        self.counts.frames += 1;
    }

    pub fn not_ready(&mut self) {
        self.counts.retried += 1;
    }

    /// A move, up or cancel of a finger not touching: its down was lost,
    /// refused, or it was taken away already.
    pub fn stray(&mut self, phase: u8) {
        self.counts.strays += 1;
        if phase == touch::UP {
            self.say("a finger lifted that was not touching: its down was lost or refused");
        }
    }

    /// Windows refused `frame` at `now`, saying `code`.
    pub fn refused(&mut self, code: u32, frame: &[Contact], now: Instant) {
        self.counts.refused += 1;
        let contacts: Vec<String> = frame
            .iter()
            .map(|c| format!("{} {} at {},{}", c.id, phase_name(c.phase), c.x, c.y))
            .collect();
        let line = format!(
            "Windows refused a frame at {} (fingers {}): error {code}{}",
            self.time(now),
            contacts.join(", "),
            error_name(code)
        );
        self.say(&line);
    }

    /// The contact `f` lifted (`Up`) or was taken back (`Cancel`) at `now`.
    pub fn lifted(&mut self, f: &Finger, phase: Phase, now: Instant) {
        if phase == Phase::Up {
            self.counts.played += 1;
        } else {
            self.counts.cancelled += 1;
        }
        let how = if phase == Phase::Up {
            "up"
        } else {
            "taken back"
        };
        let line = format!(
            "finger {} down at {} at {}, {how} at {} at {}: {} ms, {} frames, \
             {} px at most from where it touched, {}",
            f.id,
            self.time(f.down),
            point(f.start),
            self.time(now),
            point(f.at),
            now.saturating_duration_since(f.down).as_millis(),
            f.frames,
            f.farthest,
            self.place(f.start)
        );
        self.say(&line);
    }

    /// The contact `f` was lost at `now`: Windows refused a frame.
    pub fn lost(&mut self, f: &Finger, now: Instant) {
        self.counts.lost += 1;
        let line = format!(
            "finger {} down at {} at {}, lost at {} after {} ms, {} frames, {}; touch starts again",
            f.id,
            self.time(f.down),
            point(f.start),
            self.time(now),
            now.saturating_duration_since(f.down).as_millis(),
            f.frames,
            self.place(f.start)
        );
        self.say(&line);
    }

    /// Says `line`, unless too many were said since the last summary.
    pub fn say(&mut self, line: &str) {
        if self.said < MOST_LINES {
            self.said += 1;
            self.lines.push(format!("{PREFIX} {line}"));
        } else {
            self.left_out += 1;
        }
    }

    /// How long until the summary is due; `None` while nothing happened.
    pub fn summary_due(&self, now: Instant) -> Option<Duration> {
        self.since
            .map(|t| (t + SUMMARY_EVERY).saturating_duration_since(now))
    }

    /// Says the summary, if it is due at `now`.
    pub fn tick(&mut self, now: Instant) {
        let Some(since) = self.since else {
            return;
        };
        let took = now.saturating_duration_since(since);
        if took < SUMMARY_EVERY {
            return;
        }
        let c = self.counts;
        let left_out = match self.left_out {
            0 => String::new(),
            n => format!("; {n} lines left out"),
        };
        self.lines.push(format!(
            "{PREFIX} in {:.1} s: {} taps sent ({} ups), {} injected, {} failed, {} taken back; \
             {} frames played, {} refused, {} played again; {} moves or ups of fingers not \
             touching{left_out}",
            took.as_secs_f64(),
            c.downs,
            c.ups,
            c.played,
            c.lost,
            c.cancelled,
            c.frames,
            c.refused,
            c.retried,
            c.strays,
        ));
        self.counts = Counts::default();
        self.since = None;
        self.said = 0;
        self.left_out = 0;
    }

    /// `at` as seconds since the fingers were first ready.
    fn time(&self, at: Instant) -> String {
        format!(
            "{:.3} s",
            at.saturating_duration_since(self.start).as_secs_f64()
        )
    }

    /// The monitor, and where `at` is on it.
    fn place(&self, at: (i32, i32)) -> String {
        match self.area {
            Some(a) => format!(
                "on {} ({},{} {}x{}; {},{} on it)",
                self.monitor,
                a.x,
                a.y,
                a.width,
                a.height,
                at.0.saturating_sub(a.x),
                at.1.saturating_sub(a.y)
            ),
            None => "on the monitor shown".into(),
        }
    }
}

fn point((x, y): (i32, i32)) -> String {
    format!("{x},{y}")
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Down => "down",
        Phase::Held => "held",
        Phase::Up => "up",
        Phase::Cancel => "cancel",
    }
}

/// What the error codes touch injection gives mean.
fn error_name(code: u32) -> &'static str {
    match code {
        5 => " (access denied: the secure desktop, or a window of higher integrity)",
        21 => " (not ready: too close to the frame before)",
        50 => " (touch injection is not available)",
        87 => " (invalid parameter: contacts that do not follow from the last frame, or a point off the desktop)",
        _ => "",
    }
}
