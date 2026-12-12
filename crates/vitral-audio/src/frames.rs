// SPDX-License-Identifier: AGPL-3.0-only
//! Sound as recorded, in pieces of any length ([`Chunk`]), cut into the
//! frames of 10 ms the encoder takes, one for each 10 ms of the clock,
//! whatever the recorder does ([`Framer`]).
//!
//! Each sample has a place on a timeline that starts with the first piece:
//! a piece that follows the one before (near where the count of samples
//! says, and with no break the recorder said) goes right after it, so the
//! frames are as steady as the sound card; the timeline follows the
//! recorder's clock slowly, so that it never drifts from it. How near is
//! learnt from how much the recorder's times scatter: a recorder that
//! stamps its pieces with the sound card's clock is followed within 2 ms,
//! one stamped as it is read within up to [`TOLERANCE`]. Another piece goes
//! where its time says: what lies between is silence.
//!
//! A frame goes as soon as its sound came. One whose sound has not all come
//! goes anyway, with silence for what is missing, once its end is past by
//! as long as 95 % of the frames of the last seconds took to come (the
//! piece that holds a frame's end may be longer than a frame, and come
//! later), and a little more, one frame at first ([`SLACK`]), [`MAX_WAIT`]
//! at most: so the receiver gets a packet every 10 ms and never runs dry
//! while the recorder pauses. Sound that comes after its frame went is
//! dropped, so the stream neither stretches nor drifts; that more then
//! grows to how late it came, up to [`MAX_SLACK`], so that a recorder that
//! is late now and then (a thread kept waiting on a busy computer, an audio
//! engine that falls behind) loses sound once, not each time. It shrinks
//! back slowly while all comes in time.

use std::time::{Duration, Instant};

use crate::{CHANNELS, FRAME, FRAME_US, RATE};

/// The furthest a piece's time may be from the count of samples before it
/// and still follow it, for a recorder whose times scatter.
pub const TOLERANCE: Duration = Duration::from_millis(20);
/// The nearest, for a recorder whose times do not.
pub const MIN_TOLERANCE: Duration = Duration::from_millis(2);
/// How far a following piece's time is from the count, on average, until
/// the framer learns it, in microseconds.
const SCATTER: i64 = 5_000;
/// How much longer than frames usually take to come a frame waits for its
/// sound, before what is missing of it is silence: one frame at first.
pub const SLACK: Duration = Duration::from_micros(FRAME_US as u64);
/// The most it grows to, after sound came late.
pub const MAX_SLACK: Duration = Duration::from_millis(40);
/// Added to how late sound came, for the next a little later.
const MARGIN: Duration = Duration::from_millis(2);
/// How often, while no sound comes late, the wait shrinks, and by how much.
const SHRINK_EVERY: Duration = Duration::from_secs(2);
const SHRINK: Duration = Duration::from_millis(2);
/// The longest a frame waits for its sound past its end, all told.
pub const MAX_WAIT: Duration = Duration::from_millis(50);
/// The window over which the frames' time to come is looked at.
const WINDOW: Duration = Duration::from_secs(10);
/// Times to come counted, by the millisecond; the last counts all longer.
const CAME_MS: usize = 51;
/// The share of frames, in percent, whose time to come the wait covers:
/// those that come later, as after a stall, are left out. Pieces longer
/// than a frame hold the end of one frame in two to five, which it covers.
const COVERED: u32 = 95;
/// The share of a following piece's distance from the count by which the
/// timeline moves towards the recorder's clock.
const FOLLOW: i64 = 32;
/// The most sound held ahead of the next frame, in samples a channel: a
/// piece placed further starts the timeline afresh.
const MAX_AHEAD: i64 = RATE as i64;

/// A piece of sound as recorded: samples interleaved, [`CHANNELS`] of them
/// at [`RATE`], and when its first sample was recorded.
#[derive(Debug, Clone)]
pub struct Chunk {
    pub samples: Vec<f32>,
    pub at: Instant,
    /// The recorder says something was lost before this piece.
    pub discontinuity: bool,
}

/// The length of `samples` interleaved samples.
pub fn duration(samples: usize) -> Duration {
    let nanos = (samples / CHANNELS) as u128 * 1_000_000_000 / u128::from(RATE);
    Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
}

/// `a - b`, in microseconds.
fn micros(a: Instant, b: Instant) -> i64 {
    match a.checked_duration_since(b) {
        Some(d) => i64::try_from(d.as_micros()).unwrap_or(i64::MAX),
        None => -i64::try_from((b - a).as_micros()).unwrap_or(i64::MAX),
    }
}

/// `t` moved by `us` microseconds.
fn shift(t: Instant, us: i64) -> Instant {
    let by = Duration::from_micros(us.unsigned_abs());
    if us >= 0 {
        t + by
    } else {
        t.checked_sub(by).unwrap_or(t)
    }
}

/// What the framer had to make up, for the log.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Frames sent before all their sound came, or that end in a pause of
    /// the recorder, with silence for what is missing.
    pub filled: u64,
    /// Sound dropped because it came after its frame went, in samples a
    /// channel.
    pub late: u64,
    /// Pieces placed by their time rather than after the one before.
    pub placed: u64,
}

/// Cuts pieces of sound into frames, one each 10 ms.
#[derive(Debug)]
pub struct Framer {
    /// When the timeline's sample 0 was recorded, once a piece came.
    origin: Option<Instant>,
    /// The first sample of the next frame, a channel.
    next: i64,
    /// The samples from `next` on, interleaved; what never came is zero.
    held: Vec<f32>,
    /// Where a piece that follows the last one goes.
    cursor: i64,
    /// Where the last pause the timeline holds ends: what lies before it,
    /// back to the piece before, is silence made up.
    resumed: i64,
    /// How far following pieces' times were from the count, on average,
    /// in microseconds.
    scatter: i64,
    /// How long frames took to come after their end, by the millisecond:
    /// in this window and in the one before; and when this one began.
    came: [[u32; CAME_MS]; 2],
    window: Option<Instant>,
    /// Within how long [`COVERED`] % of them came, once one came.
    usual: Option<Duration>,
    /// When the last piece came.
    heard_at: Option<Instant>,
    /// How much longer than usual a frame waits; when sound last came late,
    /// and when the wait last shrank.
    slack: Duration,
    late_at: Option<Instant>,
    shrunk_at: Option<Instant>,
    pub stats: Stats,
}

impl Default for Framer {
    fn default() -> Self {
        Self {
            origin: None,
            next: 0,
            held: Vec::new(),
            cursor: 0,
            resumed: 0,
            scatter: SCATTER,
            came: [[0; CAME_MS]; 2],
            window: None,
            usual: None,
            heard_at: None,
            slack: SLACK,
            late_at: None,
            shrunk_at: None,
            stats: Stats::default(),
        }
    }
}

impl Framer {
    /// When sample `pos` of the timeline was recorded.
    fn time_of(origin: Instant, pos: i64) -> Instant {
        let us = i128::from(pos) * 1_000_000 / i128::from(RATE);
        shift(origin, i64::try_from(us).unwrap_or(i64::MAX))
    }

    /// The sample of the timeline recorded at `t`.
    fn pos_of(origin: Instant, t: Instant) -> i64 {
        let us = i128::from(micros(t, origin));
        let pos = (us * i128::from(RATE) + 500_000) / 1_000_000;
        i64::try_from(pos).unwrap_or(i64::MAX)
    }

    /// Takes a piece of sound that came at `now`.
    pub fn push(&mut self, chunk: Chunk, now: Instant) {
        let n = (chunk.samples.len() / CHANNELS) as i64;
        if n == 0 {
            return;
        }
        self.heard_at = Some(now);
        let first = self.origin.is_none();
        let mut origin = *self.origin.get_or_insert(chunk.at);
        let off = micros(chunk.at, Self::time_of(origin, self.cursor));
        let near = off.unsigned_abs() <= self.tolerance().as_micros() as u64;
        let pos = if near && !chunk.discontinuity {
            // The timeline follows the recorder's clock, slowly.
            origin = shift(origin, off / FOLLOW);
            self.origin = Some(origin);
            self.scatter += (off.abs() - self.scatter) / FOLLOW;
            self.cursor
        } else {
            // No sound is recorded later than it can be handed over.
            let latest = now.checked_sub(duration(chunk.samples.len()));
            self.stats.placed += u64::from(!first);
            Self::pos_of(origin, chunk.at.min(latest.unwrap_or(now)))
        };
        if pos - self.next > MAX_AHEAD {
            // Far ahead of the frames sent: the timeline goes on from there.
            self.next = pos;
            self.held.clear();
        }
        // What comes for a frame that went is dropped.
        let skip = (self.next - pos).clamp(0, n);
        if skip > 0 {
            self.stats.late += skip as u64;
            self.late(origin, pos, now);
        }
        if skip < n {
            let from = ((pos + skip - self.next) as usize) * CHANNELS;
            let to = from + ((n - skip) as usize) * CHANNELS;
            if self.held.len() < to {
                self.held.resize(to, 0.0);
            }
            let first = (skip as usize) * CHANNELS;
            self.held[from..to].copy_from_slice(&chunk.samples[first..first + to - from]);
        }
        if pos > self.cursor {
            self.resumed = pos;
        }
        self.cursor = pos + n;
    }

    /// How far a piece's time may be from the count and still follow it:
    /// six times as far as they scatter, and a millisecond.
    pub fn tolerance(&self) -> Duration {
        let us = (self.scatter * 6 + 1_000).unsigned_abs();
        Duration::from_micros(us).clamp(MIN_TOLERANCE, TOLERANCE)
    }

    /// How long past its end a frame waits for its sound now.
    pub fn wait(&self) -> Duration {
        let usual = self
            .usual
            .unwrap_or(Duration::from_micros(u64::from(FRAME_US)));
        (usual + self.slack).min(MAX_WAIT)
    }

    /// How much longer than frames usually take to come a frame waits now.
    pub fn slack(&self) -> Duration {
        self.slack
    }

    /// Sound recorded at `pos` came at `now`, after its frame went: the
    /// wait grows to cover it next time.
    fn late(&mut self, origin: Instant, pos: i64, now: Instant) {
        // The frames that went end at `next`, one frame apart.
        let frame = FRAME as i64;
        let end = Self::time_of(origin, self.next - (self.next - pos - 1) / frame * frame);
        let usual = self.wait().saturating_sub(self.slack);
        let after = Duration::from_micros(micros(now, end).max(0).unsigned_abs());
        let wanted = after.saturating_sub(usual) + MARGIN;
        self.slack = wanted.clamp(self.slack, MAX_SLACK);
        self.late_at = Some(now);
    }

    /// Shrinks the wait a little while no sound comes late.
    fn shrink(&mut self, now: Instant) {
        let quiet = |t: Option<Instant>| t.is_none_or(|t| now.duration_since(t) > SHRINK_EVERY);
        if self.slack > SLACK && quiet(self.late_at) && quiet(self.shrunk_at) {
            self.slack = self.slack.saturating_sub(SHRINK).max(SLACK);
            self.shrunk_at = Some(now);
        }
    }

    /// A frame came whole at `now`, `us` microseconds after its end.
    fn came(&mut self, us: i64, now: Instant) {
        if self
            .window
            .is_none_or(|since| now.duration_since(since) > WINDOW)
        {
            self.came = [self.came[0], [0; CAME_MS]];
            self.came.swap(0, 1);
            self.window = Some(now);
        }
        let ms = usize::try_from(us.max(0) / 1000)
            .unwrap_or(0)
            .min(CAME_MS - 1);
        self.came[0][ms] += 1;
        let count = |ms: usize| self.came[0][ms] + self.came[1][ms];
        let all: u32 = (0..CAME_MS).map(count).sum();
        let mut within = 0;
        for ms in 0..CAME_MS {
            within += count(ms);
            if within * 100 >= all * COVERED {
                self.usual = Some(Duration::from_millis(ms as u64 + 1));
                break;
            }
        }
    }

    /// When the next frame goes even if its sound has not all come.
    fn due(&self, origin: Instant) -> Instant {
        Self::time_of(origin, self.next + FRAME as i64) + self.wait()
    }

    /// The next frame, and when its first sample was recorded, if it is to
    /// go at `now`: its sound came, or its time is past.
    pub fn pop(&mut self, now: Instant) -> Option<(Vec<f32>, Instant)> {
        let origin = self.origin?;
        let len = FRAME * CHANNELS;
        let end = self.next + FRAME as i64;
        if self.held.len() < len {
            if now < self.due(origin) {
                return None;
            }
            self.stats.filled += 1;
            self.held.resize(len, 0.0);
        } else if end <= self.resumed {
            // It ends in a pause, whole once sound came after it.
            self.stats.filled += 1;
        } else {
            self.came(micros(now, Self::time_of(origin, end)), now);
        }
        let rest = self.held.split_off(len);
        let frame = std::mem::replace(&mut self.held, rest);
        let at = Self::time_of(origin, self.next);
        self.next = end;
        self.shrink(now);
        Some((frame, at))
    }

    /// How long from `now` until the next frame is to go; zero if it is
    /// to go now, `None` until a piece came.
    pub fn due_in(&self, now: Instant) -> Option<Duration> {
        let origin = self.origin?;
        if self.held.len() >= FRAME * CHANNELS {
            return Some(Duration::ZERO);
        }
        Some(self.due(origin).saturating_duration_since(now))
    }

    /// How long the recorder has given nothing, once it gave something.
    pub fn quiet_for(&self, now: Instant) -> Option<Duration> {
        Some(now.saturating_duration_since(self.heard_at?))
    }
}

#[cfg(test)]
pub(crate) mod tests;
