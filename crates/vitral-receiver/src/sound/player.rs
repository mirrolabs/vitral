// SPDX-License-Identifier: AGPL-3.0-only
//! The player of the computer's sound, called by the output device for each
//! buffer it plays: it plays what the stream decoded (48 kHz, stereo) at the
//! pace of the device, as the browser's worklet does (`www/audio-worklet.js`).
//! It waits until it holds the buffer the stream asks for, when it starts and
//! each time it ran dry, and says how much it holds ([`Player::heard`]), so
//! that the stream conceals in time a packet that has not come. Sound held
//! well past the buffer, as after a burst, is dropped down to it, crossfaded.
//! The sound fades out over [`FADE_MS`] before the player runs dry and fades
//! in when it plays again, so that neither edge clicks. A device at another
//! rate than 48 kHz is resampled, linearly.

use std::collections::VecDeque;

/// The rate of the decoded sound.
pub const RATE: u32 = 48_000;
/// The sound held at most: two seconds.
const CAPACITY: usize = RATE as usize * 2;
/// Past the buffer by this much, sound is dropped down to it.
const EXCESS_MS: f64 = 40.0;
/// The length of a fade and of a crossfade, in ms: long enough to remove the
/// click of a step, short enough to keep the sound around it.
pub const FADE_MS: f64 = 4.0;

/// The gain of the next sample, from the gain of the last one, when `left`
/// samples remain before the player runs dry and a fade lasts `fade` samples.
///
/// The gain follows `left / fade` down, so it reaches zero with the last
/// sample, and rises by at most `1 / fade` a sample, so sound that comes again
/// fades in. As `nextGain` of `www/audio-worklet.js`.
pub fn next_gain(gain: f32, left: f64, fade: usize) -> f32 {
    let fade = fade.max(1) as f64;
    (left / fade).min(1.0).min(f64::from(gain) + 1.0 / fade) as f32
}

/// What the player says of itself.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Heard {
    /// The sound it holds, in milliseconds.
    pub held_ms: f64,
    /// Whether it plays, or waits to hold the buffer.
    pub playing: bool,
    /// Whether it ran dry, while sound was awaited, since it last said.
    pub ran_dry: bool,
}

/// What the player played, for tests and the log.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Played {
    /// Frames given to the device, sound or silence.
    pub frames: u64,
    /// Frames of sound among them.
    pub sounding: u64,
    /// Times the left channel rose through zero.
    pub rises: u64,
    /// The sum of the squares of the left channel.
    pub energy: f64,
    /// Times it ran dry while sound was awaited.
    pub ran_dry: u64,
}

/// The sound waiting to be played, and how it is played.
#[derive(Debug)]
pub struct Player {
    held: VecDeque<[f32; 2]>,
    playing: bool,
    ran_dry: bool,
    target_ms: f64,
    silent: bool,
    /// Where the next sample is read, between two, when the device's rate
    /// is not 48 kHz.
    frac: f64,
    /// The gain of the last sample, between 0 and 1.
    gain: f32,
    /// The start of the sound last dropped, which fades out over the sound
    /// kept for `crossing` samples more.
    older: VecDeque<[f32; 2]>,
    crossing: usize,
    last: f32,
    pub played: Played,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            held: VecDeque::new(),
            playing: false,
            ran_dry: false,
            target_ms: vitral_receiver_core::jitter::START_MS,
            silent: true,
            frac: 0.0,
            gain: 0.0,
            older: VecDeque::new(),
            crossing: 0,
            last: 0.0,
            played: Played::default(),
        }
    }
}

impl Player {
    /// Forgets the sound held, for a new stream or none.
    pub fn reset(&mut self) {
        self.held.clear();
        (self.playing, self.ran_dry, self.frac) = (false, false, 0.0);
        self.crossing = 0;
    }

    /// Adds decoded sound: `pcm` is interleaved, of `channels` channels (1
    /// or 2); a mono stream plays on both sides. Past [`CAPACITY`], the rest
    /// is dropped.
    pub fn push(&mut self, pcm: &[f32], channels: usize) {
        let room = CAPACITY.saturating_sub(self.held.len());
        let frames = pcm.chunks_exact(channels.max(1)).take(room);
        self.held.extend(frames.map(|f| match f {
            [l, r, ..] => [*l, *r],
            [m] => [*m, *m],
            [] => [0.0, 0.0],
        }));
    }

    /// The buffer to hold before playing, in ms, and whether silence is
    /// played: running dry then is no underrun.
    pub fn set_target(&mut self, ms: f64, silent: bool) {
        (self.target_ms, self.silent) = (ms, silent);
    }

    pub fn held_ms(&self) -> f64 {
        self.held.len() as f64 * 1000.0 / f64::from(RATE)
    }

    /// What the player holds now; the underrun said is cleared.
    pub fn heard(&mut self) -> Heard {
        Heard {
            held_ms: self.held_ms(),
            playing: self.playing,
            ran_dry: std::mem::take(&mut self.ran_dry),
        }
    }

    /// Fills `out`, interleaved, of `channels` channels at `rate` Hz, with
    /// the sound held, or silence. Stereo goes to the first two channels;
    /// a mono device gets both sides mixed.
    pub fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) {
        let channels = channels.max(1);
        let step = f64::from(RATE) / f64::from(rate.max(1));
        let fade = ((f64::from(rate) * FADE_MS / 1000.0).round() as usize).max(1);
        if !self.playing && self.held_ms() >= self.target_ms {
            (self.playing, self.gain) = (true, 0.0);
        }
        if self.playing && self.held_ms() > self.target_ms + EXCESS_MS {
            let drop = ((self.held_ms() - self.target_ms) * f64::from(RATE) / 1000.0) as usize;
            // What the crossfade reads of the sound dropped, at the device's rate.
            let keep = (fade as f64 * step).ceil() as usize + 2;
            let dropped = self.held.drain(..drop.min(self.held.len()));
            self.older = dropped.take(keep).collect();
            self.crossing = fade;
        }
        for frame in out.chunks_mut(channels) {
            let [l, r] = self.next(step, fade);
            match frame {
                [m] => *m = (l + r) / 2.0,
                [a, b, rest @ ..] => {
                    (*a, *b) = (l, r);
                    rest.fill(0.0);
                }
                [] => {}
            }
        }
    }

    /// The next frame at the device's rate, `step` frames of the sound's
    /// apart, with fades of `fade` frames.
    fn next(&mut self, step: f64, fade: usize) -> [f32; 2] {
        self.played.frames += 1;
        if !self.playing {
            return [0.0; 2];
        }
        let (Some(a), Some(b)) = (self.held.front(), self.held.get(1)) else {
            self.playing = false;
            if !self.silent {
                self.ran_dry = true;
                self.played.ran_dry += 1;
            }
            return [0.0; 2];
        };
        let f = self.frac as f32;
        let mut out = between(*a, *b, f);
        if self.crossing > 0 {
            if let (Some(oa), Some(ob)) = (self.older.front(), self.older.get(1)) {
                let k = self.crossing as f32 / fade.max(1) as f32;
                out = between(out, between(*oa, *ob, f), k);
            }
            self.crossing -= 1;
        }
        // The last sample is read between the last two frames held.
        let left = (self.held.len() - 1) as f64 / step;
        self.gain = next_gain(self.gain, left, fade);
        out = out.map(|side| side * self.gain);
        self.frac += step;
        let whole = self.frac.floor() as usize;
        self.frac -= whole as f64;
        self.held.drain(..whole.min(self.held.len()));
        self.older.drain(..whole.min(self.older.len()));
        let p = &mut self.played;
        p.sounding += 1;
        if self.last < 0.0 && out[0] >= 0.0 {
            p.rises += 1;
        }
        self.last = out[0];
        p.energy += f64::from(out[0]) * f64::from(out[0]);
        out
    }
}

/// The frame `f` of the way from `a` to `b`.
fn between(a: [f32; 2], b: [f32; 2], f: f32) -> [f32; 2] {
    [a[0] * (1.0 - f) + b[0] * f, a[1] * (1.0 - f) + b[1] * f]
}
