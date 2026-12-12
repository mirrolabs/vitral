// SPDX-License-Identifier: AGPL-3.0-only
//! Film mode: whether a video plays steadily while this device's user
//! touches nothing, and when each of its frames is then due ([`Film`]).
//!
//! A link over Wi-Fi holds its data for 100 to 200 ms now and then, and
//! hands it over in a burst. Shown as they arrive, a film's pictures then
//! stick and jump. In film mode each frame is shown a fixed delay after the
//! sender stamped it, so a burst plays out at the cadence the frames were
//! made at ([`crate::playout`]). The delay is only paid where nobody waits
//! for an answer:
//!
//! 1. Film mode begins once frames that carry video came for [`STEADY_MS`]
//!    at [`LEAST_RATE`] a second or more, evenly ([`UNEVEN`]), and nobody
//!    acted on the screen for [`QUIET_MS`]: this device sent no input, and
//!    the computer's cursor and text cursor did not move
//!    ([`Film::computer`]).
//! 2. Film mode ends at once when somebody acts on the screen, when a frame
//!    comes later than the longest delay covers ([`TOO_LATE_MS`]), and when
//!    the video stops ([`BREAK_MS`]).
//!
//! A user who drives the screen from the computer, dragging a window or
//! playing a game shown on this device, must see no delay either. The
//! sender says where the computer's cursor and its text cursor are, and a
//! move of either counts as input does. Keys pressed at the computer that
//! move neither, as in a game played with the keyboard alone, are not
//! known here: such a picture plays with the film's delay.
//!
//! The delay follows the lateness measured: how much later than the fastest
//! frame of the last seconds each frame arrived, by the sender's stamps
//! (`sent_us` of `Commit`, spec §5.11). It is the greatest lateness of the
//! last [`LATE_KEPT_MS`] plus [`MARGIN_MS`], or the buffer of the sound
//! where that is longer ([`Film::set_audio`]), within [`MIN_MS`] and
//! [`MAX_MS`], plus the time the decoder takes ([`Film::decoded`]): a frame
//! that arrives as late as the delay covers still has its picture in time.
//! The delay is reached little by little ([`UP`], [`DOWN`]), so that
//! entering film mode shows as no pause.

use std::collections::VecDeque;

/// The shortest delay, in milliseconds.
pub const MIN_MS: f64 = 60.0;
/// The longest delay, in milliseconds: what a user accepts for a film.
pub const MAX_MS: f64 = 150.0;
/// Added to the greatest lateness measured, in milliseconds, to cover a
/// frame slightly later than any seen.
const MARGIN_MS: f64 = 20.0;
/// How long video frames must have come steadily, in milliseconds.
pub const STEADY_MS: f64 = 1000.0;
/// How long nobody must have acted on the screen, in milliseconds.
pub const QUIET_MS: f64 = 1000.0;
/// The fewest video frames in [`STEADY_MS`] that make a film.
const LEAST_RATE: usize = 20;
/// The time between two video frames, in milliseconds, past which they are
/// not steady: 10 frames a second.
const GAP_MS: f64 = 100.0;
/// The mean deviation of the times between frames, as a share of their
/// mean, up to which they count as even. A film of 24 pictures a second
/// captured from a 60 Hz screen alternates 33 and 50 ms, a share of 0.2;
/// scrolling and typing come in bursts well above.
const UNEVEN: f64 = 0.35;
/// How long after the last video frame another frame still belongs to the
/// film, in milliseconds, by the sender's stamps.
const BREAK_MS: f64 = 250.0;
/// How much later than [`MAX_MS`] a frame may come, in milliseconds, before
/// the link's pause counts as longer than the buffer.
const TOO_LATE_MS: f64 = 50.0;
/// How far back the fastest frame is looked for, in milliseconds: short
/// enough to follow two clocks that drift apart.
const FASTEST_KEPT_MS: f64 = 10_000.0;
/// How far back the greatest lateness is kept, in milliseconds: pauses of a
/// Wi-Fi link come seconds apart.
const LATE_KEPT_MS: f64 = 30_000.0;
/// How fast the delay grows, as a share of the film's time: 100 ms take
/// half a second, a frame repeated now and then rather than a pause.
const UP: f64 = 0.2;
/// How fast the delay shrinks, as a share of the film's time.
const DOWN: f64 = 0.05;
/// The longest time allowed for the decoder, in milliseconds: one that
/// takes longer now and then is waited for when it does.
const DECODE_MOST_MS: f64 = 50.0;
/// What is left of the time allowed for the decoder after each picture
/// that took less: halved in about a second of film.
const DECODE_KEPT: f64 = 0.98;
/// Added to the time the decoder takes, in milliseconds, for the frame to
/// be given to it in time ([`Film::lead_ms`]): a timer of the browser may
/// fire this late.
const LEAD_MARGIN_MS: f64 = 10.0;

/// Whether a film plays, and the delay its frames are shown after.
#[derive(Debug, Default)]
pub struct Film {
    /// Film mode is never entered (`?film=off`).
    disabled: bool,
    on: bool,
    /// When somebody last acted on the screen, by the browser's clock.
    input: Option<f64>,
    /// The sender's stamps of the video frames of the last [`STEADY_MS`]
    /// that came steadily, and the stamp of the first of that run.
    run: VecDeque<f64>,
    run_began: Option<f64>,
    /// The sender's stamp of the last video frame, and of the last frame.
    last_video: Option<f64>,
    last_sent: Option<f64>,
    /// When frames arrived and how long after their stamp, the shortest
    /// first: its front is the fastest frame kept.
    fastest: VecDeque<(f64, f64)>,
    /// When frames arrived and how late, the latest first.
    latest: VecDeque<(f64, f64)>,
    /// The delay in force, in milliseconds, and the last time given.
    delay: f64,
    last_due: f64,
    /// The buffer of the sound being played, in milliseconds.
    audio: Option<f64>,
    /// The time allowed for the decoder, in milliseconds.
    decode: f64,
    entered: u32,
    /// Why film mode last ended, for the log.
    left: &'static str,
}

impl Film {
    /// A film mode that is never entered if `disabled`.
    pub fn new(disabled: bool) -> Self {
        Film {
            disabled,
            ..Film::default()
        }
    }

    /// True while a film plays.
    pub fn on(&self) -> bool {
        self.on
    }

    /// The delay in force, in milliseconds; zero outside film mode.
    pub fn delay_ms(&self) -> f64 {
        self.delay
    }

    /// How many times film mode began.
    pub fn entered(&self) -> u32 {
        self.entered
    }

    /// Why film mode last ended; empty if it never did.
    pub fn left(&self) -> &'static str {
        self.left
    }

    /// This device sent input at `now`. Returns true if film mode ends.
    pub fn input(&mut self, now: f64) -> bool {
        self.input = Some(now);
        self.leave("input")
    }

    /// The computer's cursor or its text cursor moved, as the sender said
    /// at `now`: its user acts on the screen. Returns true if film mode
    /// ends.
    pub fn computer(&mut self, now: f64) -> bool {
        self.input = Some(now);
        self.leave("the computer's cursor moved")
    }

    /// The sound plays after a buffer of `ms` milliseconds, or does not
    /// play (`None`): the film's delay is not shorter, so that pictures and
    /// sound stay together.
    pub fn set_audio(&mut self, ms: Option<f64>) {
        self.audio = ms;
    }

    /// The decoder handed a picture over `ms` milliseconds after it was
    /// given the frame: the delay allows for the longest such time of the
    /// last pictures, [`DECODE_MOST_MS`] at most.
    pub fn decoded(&mut self, ms: f64) {
        let ms = ms.clamp(0.0, DECODE_MOST_MS);
        self.decode = (self.decode * DECODE_KEPT).max(ms);
    }

    /// How long before a frame is due its decoder must be given it, in
    /// milliseconds.
    pub fn lead_ms(&self) -> f64 {
        self.decode + LEAD_MARGIN_MS
    }

    /// Ends film mode, for the reason `why`. Returns true if it was on.
    pub fn leave(&mut self, why: &'static str) -> bool {
        if self.on {
            self.left = why;
        }
        self.run.clear();
        self.run_began = None;
        self.delay = 0.0;
        self.last_due = 0.0;
        std::mem::take(&mut self.on)
    }

    /// A frame stamped `sent_us` by the sender arrived at `now`, in
    /// milliseconds of the browser's clock; `video` says whether it carries
    /// a video frame.
    ///
    /// Returns when the frame is due, on the browser's clock, or `None`
    /// outside film mode: the frame is then shown at once. The times given
    /// never go back.
    pub fn frame(&mut self, now: f64, sent_us: u64, video: bool) -> Option<f64> {
        let sent = sent_us as f64 / 1000.0;
        let (fastest, late) = self.lateness(now, sent);
        let stopped = self.last_video.is_some_and(|v| sent - v > BREAK_MS);
        if late > MAX_MS + TOO_LATE_MS {
            self.leave("a frame came later than the buffer covers");
        } else if stopped {
            self.leave("the video stopped");
        }
        if video {
            self.video(now, sent);
        }
        let passed = self.last_sent.map_or(0.0, |last| (sent - last).max(0.0));
        self.last_sent = Some(sent);
        if !self.on {
            return None;
        }
        let change = self.target_ms() - self.delay;
        self.delay += change.clamp(-DOWN * passed, UP * passed);
        self.last_due = self.last_due.max(sent + fastest + self.delay);
        Some(self.last_due)
    }

    /// The delay the measures ask for, in milliseconds.
    fn target_ms(&self) -> f64 {
        let late = self.latest.front().map_or(0.0, |&(_, late)| late);
        (late + MARGIN_MS)
            .max(self.audio.unwrap_or(0.0))
            .clamp(MIN_MS, MAX_MS)
            + self.decode
    }

    /// Notes a frame stamped `sent` that arrived at `now`. Returns how long
    /// after its stamp the fastest frame kept arrived, and how much later
    /// than that this one did.
    fn lateness(&mut self, now: f64, sent: f64) -> (f64, f64) {
        let trip = now - sent;
        while self.fastest.back().is_some_and(|&(_, t)| t >= trip) {
            self.fastest.pop_back();
        }
        self.fastest.push_back((now, trip));
        while self
            .fastest
            .front()
            .is_some_and(|&(at, _)| now - at > FASTEST_KEPT_MS)
        {
            self.fastest.pop_front();
        }
        let fastest = self.fastest.front().map_or(trip, |&(_, t)| t);
        let late = trip - fastest;
        while self.latest.back().is_some_and(|&(_, l)| l <= late) {
            self.latest.pop_back();
        }
        self.latest.push_back((now, late));
        while self
            .latest
            .front()
            .is_some_and(|&(at, _)| now - at > LATE_KEPT_MS)
        {
            self.latest.pop_front();
        }
        (fastest, late)
    }

    /// Notes a video frame stamped `sent` that arrived at `now`, and begins
    /// film mode if such frames came steadily for long enough.
    fn video(&mut self, now: f64, sent: f64) {
        let gap = self.last_video.replace(sent).map(|last| sent - last);
        if gap.is_none_or(|gap| !(0.0..=GAP_MS).contains(&gap)) {
            self.run.clear();
            self.run_began = None;
        }
        self.run_began.get_or_insert(sent);
        self.run.push_back(sent);
        while self.run.front().is_some_and(|&s| sent - s > STEADY_MS) {
            self.run.pop_front();
        }
        let quiet = self.input.is_none_or(|at| now - at >= QUIET_MS);
        if !self.on && !self.disabled && quiet && self.steady(sent) {
            self.on = true;
            self.delay = 0.0;
            self.entered += 1;
        }
    }

    /// True if the video frames up to the one stamped `sent` came for
    /// [`STEADY_MS`], often enough and evenly.
    fn steady(&self, sent: f64) -> bool {
        let long = self.run_began.is_some_and(|b| sent - b >= STEADY_MS);
        if !long || self.run.len() < LEAST_RATE {
            return false;
        }
        let gaps: Vec<f64> = self
            .run
            .iter()
            .zip(self.run.iter().skip(1))
            .map(|(a, b)| b - a)
            .collect();
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        let deviation = gaps.iter().map(|g| (g - mean).abs()).sum::<f64>() / gaps.len() as f64;
        deviation <= UNEVEN * mean
    }
}

#[cfg(test)]
mod tests;
