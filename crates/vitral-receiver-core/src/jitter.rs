// SPDX-License-Identifier: AGPL-3.0-only
//! The adaptive jitter buffer in front of an audio player ([`Jitter`]): when
//! to decode each packet, which packets to conceal, and how much sound the
//! player buffers before it plays, so that packets arriving late now and
//! then do not interrupt the sound.
//!
//! The player plays what it is given at the pace of the sound card. When it
//! starts or runs dry, it waits until it holds [`Jitter::target_ms`] of
//! sound, and it reports periodically how much it holds ([`Jitter::heard`]).
//! The decoding side handles packets as they arrive, in order:
//!
//! - A gap in the sequence numbers means the sender dropped packets: each
//!   missing packet is concealed (the decoder synthesizes its sound) before
//!   the next is decoded.
//! - When the player is about to run dry and the next packet has not
//!   arrived, that packet is concealed at once ([`Jitter::due_in`],
//!   [`Jitter::deadline`]). If it arrives right after, it is still played,
//!   which lengthens the buffer by one packet; older packets are dropped.
//!   "About to run dry" is the player's fade plus the receiver's lag: the
//!   time its concealed sound takes to reach the player ([`Jitter::new`]).
//! - The buffer starts at [`START_MS`] and grows only when a packet arrives
//!   later than the buffer covers, to that lateness plus a margin. Lateness
//!   is measured from the capture timestamps against the fastest packet of
//!   the last seconds. The buffer shrinks slowly while no packet is late.
//! - A packet of 2 bytes or fewer marks the start of silence: no packet is
//!   awaited until the next one, so the pause is neither concealed nor
//!   counted as late.

/// The buffer a stream starts with, in milliseconds.
pub const START_MS: f64 = 30.0;
/// The shortest buffer, in milliseconds: a little over two 10 ms packets.
pub const MIN_MS: f64 = 20.0;
/// The longest buffer, in milliseconds.
pub const MAX_MS: f64 = 200.0;
/// Added to the measured lateness, to cover a next packet slightly later.
const MARGIN_MS: f64 = 5.0;
/// The sound the player still holds when the next packet is concealed, past
/// the receiver's lag: the players fade out over their last 4 ms, so sound
/// concealed with 4 ms left reaches them before the fade begins.
const FADE_MS: f64 = 4.0;
/// The lag of the native receiver (`vitral-receiver`), for [`Jitter::new`]:
/// none. Its thread decodes the concealed packet as it finds it due, and reads
/// what the player holds under the player's lock.
///
/// Concealing earlier would replace sound that comes in time: a sender whose
/// recorder stalls for 40 ms hands over frames that arrive with less than 15 ms
/// left (`vitral-audio`, `tests/played.rs`).
pub const NATIVE_LAG_MS: f64 = 0.0;
/// The lag of the browser receiver (`vitral-web`), for [`Jitter::new`].
///
/// The concealed sound reaches the page's player after the decoder's latency,
/// the timer's lateness and the player's report, each a few milliseconds. With
/// 4 ms left, a simulated page whose decoder takes 6 ms and whose timer fires
/// 4 ms late ran dry at most stalls; with 15 ms it never does
/// (`jitter/tests/wifi.rs`).
pub const PAGE_LAG_MS: f64 = 11.0;
/// The longest run of missing packets that is concealed; a longer gap
/// restarts the stream.
const MAX_GAP: i32 = 12;
/// Packets concealed in a row at their deadline before the sender is
/// considered stopped (200 ms): what follows is silence, not lateness.
///
/// A Wi-Fi link stalls for 100 to 200 ms now and then and delivers what it held in
/// a burst: concealment covers such a stall where the buffer does not, so the
/// player fades into the decoder's concealment instead of running dry.
const MAX_CONCEALED: u32 = 20;
/// How far behind the next number a packet is dropped as late, at least every
/// packet concealed in a row; further behind, the stream restarted.
const LATE_WINDOW: i32 = if MAX_CONCEALED as i32 > MAX_GAP {
    MAX_CONCEALED as i32
} else {
    MAX_GAP
};
/// The window over which the fastest packet is tracked.
const BASE_WINDOW_MS: f64 = 10_000.0;
/// While no packet is late, a low buffer shrinks by [`SHRINK_MS`] this
/// often.
const SHRINK_EVERY_MS: f64 = 2_500.0;
const SHRINK_MS: f64 = 5.0;
/// Above this target, recover faster after an isolated Wi-Fi spike so audio
/// returns to lip-sync in seconds rather than minutes.
const FAST_SHRINK_ABOVE_MS: f64 = 50.0;
const FAST_SHRINK_EVERY_MS: f64 = 1_500.0;
const FAST_SHRINK_MS: f64 = 10.0;
/// Window within which a second late packet or underrun signals recurring
/// Wi-Fi jitter bursts rather than a one-off spike, raising an adaptive floor.
const REPEAT_WINDOW_MS: f64 = 30_000.0;
/// Upper bound of the adaptive floor so recurring jitter never locks lip-sync
/// past ~85 ms.
const FLOOR_CAP_MS: f64 = 85.0;
/// Quiet duration before the adaptive floor begins decaying back to [`MIN_MS`].
const FLOOR_DECAY_AFTER_MS: f64 = 45_000.0;
const FLOOR_DECAY_EVERY_MS: f64 = 10_000.0;

/// What to do with a packet that arrived ([`Jitter::packet`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// The number of missing packets to conceal before this one.
    pub conceal: u32,
    /// Whether to decode the packet; false for one that arrived too late.
    pub decode: bool,
}

/// Counters of one audio stream, for the log.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Packets received.
    pub packets: u64,
    /// Packets the sender dropped, which were concealed.
    pub lost: u64,
    /// Packets that arrived later than the buffer covered.
    pub late: u64,
    /// Packets concealed because they had not arrived in time.
    pub concealed: u64,
    /// Times the player ran dry while sound was awaited.
    pub underruns: u64,
}

/// The jitter buffer of one audio stream.
#[derive(Debug, Clone)]
pub struct Jitter {
    frame_ms: f64,
    /// The sound the player still holds when the next packet is concealed.
    low_ms: f64,
    /// The number of the next packet to decode, once one came.
    next: Option<u32>,
    /// The last packet concealed at its deadline, which may still be
    /// played late.
    concealed: Option<u32>,
    concealed_in_a_row: u32,
    /// A packet said silence begins: none is awaited.
    silent: bool,
    target: f64,
    /// The quickest transit (arrival less capture) of this window and of
    /// the one before, and when this one began.
    base: Option<(f64, f64, f64)>,
    /// When a packet last came late, and when the buffer last shrank.
    late_at: f64,
    shrunk_at: f64,
    /// Adaptive floor raised on recurring Wi-Fi jitter bursts to stop the
    /// shrink-underrun sawtooth, decaying back to [`MIN_MS`] once quiet.
    floor: f64,
    prev_event_at: Option<f64>,
    floor_decayed_at: f64,
    /// What the player last said: the sound it held, in ms, when, and
    /// whether it was playing; and the sound given since.
    held: f64,
    heard_at: f64,
    playing: bool,
    given: f64,
    /// The stream's counters.
    pub stats: Stats,
}

impl Jitter {
    /// The buffer of a stream whose packets hold `frame_us` of sound each,
    /// played by a receiver whose concealed sound reaches the player `lag_ms`
    /// after its deadline ([`NATIVE_LAG_MS`], [`PAGE_LAG_MS`]).
    pub fn new(frame_us: u32, lag_ms: f64) -> Self {
        Self {
            frame_ms: f64::from(frame_us) / 1000.0,
            low_ms: FADE_MS + lag_ms.max(0.0),
            next: None,
            concealed: None,
            concealed_in_a_row: 0,
            silent: false,
            target: START_MS,
            base: None,
            late_at: 0.0,
            shrunk_at: 0.0,
            floor: MIN_MS,
            prev_event_at: None,
            floor_decayed_at: 0.0,
            held: 0.0,
            heard_at: 0.0,
            playing: false,
            given: 0.0,
            stats: Stats::default(),
        }
    }

    /// The sound the player should hold before it plays, in milliseconds.
    pub fn target_ms(&self) -> f64 {
        self.target
    }

    /// The length of one packet, in milliseconds.
    pub fn frame_ms(&self) -> f64 {
        self.frame_ms
    }

    /// Returns true while silence plays and no packet is awaited.
    pub fn silent(&self) -> bool {
        self.silent
    }

    /// Records the arrival of packet `seq`, `len` bytes captured at
    /// `captured_us` on the sender's clock, at `now_ms` on this side's
    /// clock, and returns what to do with it.
    pub fn packet(&mut self, seq: u32, captured_us: u64, len: usize, now_ms: f64) -> Plan {
        self.stats.packets += 1;
        let is_silent = len <= 2;
        let was_silent = std::mem::replace(&mut self.silent, is_silent);
        // Silence markers and the first packet ending a silence may arrive
        // after a sender sleep or radio power-save wake; skip transit timing
        // so they neither poison the baseline nor inflate the buffer.
        let late_by = if was_silent || is_silent {
            0.0
        } else {
            self.transit(captured_us, now_ms)
        };
        let Some(next) = self.next else {
            return self.take(seq, 0);
        };
        let ahead = seq.wrapping_sub(next) as i32;
        // A packet that came later than the buffer covers makes it longer.
        if late_by > self.target {
            self.stats.late += 1;
            let needed = (late_by + MARGIN_MS).clamp(self.target, MAX_MS);
            self.record_jitter_event(now_ms, needed);
            self.target = needed;
        } else {
            self.shrink(now_ms);
        }
        match ahead {
            0 => self.take(seq, 0),
            1..=MAX_GAP => {
                let missing = ahead as u32;
                self.stats.lost += u64::from(missing);
                self.take(seq, missing)
            }
            -1 if self.concealed == Some(seq) => {
                // The packet concealed at its deadline arrives just after it.
                // Played late, it lengthens the buffer by one packet.
                self.concealed = None;
                self.concealed_in_a_row = 0;
                self.given += self.frame_ms;
                Plan {
                    conceal: 0,
                    decode: true,
                }
            }
            a if (-LATE_WINDOW..0).contains(&a) => Plan {
                conceal: 0,
                decode: false,
            },
            // Far from the expected number: the stream restarted.
            _ => self.take(seq, 0),
        }
    }

    /// Decodes `seq` after concealing `missing` packets.
    fn take(&mut self, seq: u32, missing: u32) -> Plan {
        self.next = Some(seq.wrapping_add(1));
        self.concealed = None;
        self.concealed_in_a_row = 0;
        self.given += f64::from(missing + 1) * self.frame_ms;
        Plan {
            conceal: missing,
            decode: true,
        }
    }

    /// How much later than the quickest packet of the last seconds this one
    /// came, in milliseconds.
    fn transit(&mut self, captured_us: u64, now_ms: f64) -> f64 {
        let transit = now_ms - captured_us as f64 / 1000.0;
        let (current, previous, since) = match self.base {
            None => (transit, transit, now_ms),
            Some((current, _, since)) if now_ms - since > BASE_WINDOW_MS => {
                (transit, current, now_ms)
            }
            Some((current, previous, since)) => (current.min(transit), previous, since),
        };
        self.base = Some((current, previous, since));
        transit - current.min(previous)
    }

    /// Records a late arrival or underrun; when bursts repeat within
    /// [`REPEAT_WINDOW_MS`], raises the decaying floor so the buffer does not
    /// plunge right back into another underrun a few seconds later.
    fn record_jitter_event(&mut self, now_ms: f64, needed_ms: f64) {
        if self
            .prev_event_at
            .is_some_and(|prev| now_ms > prev && now_ms - prev <= REPEAT_WINDOW_MS)
        {
            let raised = needed_ms.max(self.floor + self.frame_ms);
            self.floor = raised.clamp(self.floor, FLOOR_CAP_MS);
        }
        self.prev_event_at = Some(now_ms);
        self.late_at = now_ms;
        self.floor_decayed_at = now_ms;
    }

    /// Shrinks the buffer while no packet comes late: faster when recovering
    /// from an elevated spike above [`FAST_SHRINK_ABOVE_MS`], gentler near
    /// [`MIN_MS`] to avoid underruns, never dropping below the adaptive floor.
    fn shrink(&mut self, now_ms: f64) {
        if self.floor > MIN_MS
            && now_ms - self.late_at >= FLOOR_DECAY_AFTER_MS
            && now_ms - self.floor_decayed_at >= FLOOR_DECAY_EVERY_MS
        {
            self.floor_decayed_at = now_ms;
            self.floor = (self.floor - SHRINK_MS).max(MIN_MS);
        }
        let (every, step) = if self.target > FAST_SHRINK_ABOVE_MS {
            (FAST_SHRINK_EVERY_MS, FAST_SHRINK_MS)
        } else {
            (SHRINK_EVERY_MS, SHRINK_MS)
        };
        if now_ms - self.late_at > every && now_ms - self.shrunk_at > every {
            self.shrunk_at = now_ms;
            self.target = (self.target - step).max(self.floor);
        }
    }

    /// Records the player's report at `now_ms`: it holds `held_ms` of
    /// sound, is `playing` or not, and `ran_dry` since its last report. A
    /// run dry while sound was awaited grows the buffer by one packet.
    ///
    /// `held_ms` includes the sound given to the decoder that has not reached
    /// the player yet: the credit for every packet given before this call ends
    /// here.
    pub fn heard(&mut self, held_ms: f64, playing: bool, ran_dry: bool, now_ms: f64) {
        (self.held, self.playing, self.heard_at, self.given) = (held_ms, playing, now_ms, 0.0);
        if ran_dry && !self.silent && self.next.is_some() {
            self.stats.underruns += 1;
            let needed = (self.target + self.frame_ms).min(MAX_MS);
            self.record_jitter_event(now_ms, needed);
            self.target = needed;
        }
    }

    /// The sound the player holds at `now_ms`, in milliseconds, estimated
    /// from its last report and the sound given since.
    pub fn held_ms(&self, now_ms: f64) -> f64 {
        let spent = if self.playing {
            now_ms - self.heard_at
        } else {
            0.0
        };
        (self.held - spent + self.given).max(0.0)
    }

    /// The delay, in milliseconds, after which the next packet must be
    /// concealed if it has not arrived; `None` while no packet is awaited.
    pub fn due_in(&self, now_ms: f64) -> Option<f64> {
        if self.silent || !self.playing || self.next.is_none() {
            return None;
        }
        Some((self.held_ms(now_ms) - self.low_ms).max(0.0))
    }

    /// Called when the delay [`Jitter::due_in`] returned has passed. Returns
    /// true if the next packet must be concealed now. After 20 packets
    /// concealed in a row, the sender is considered quiet and silence is
    /// played.
    pub fn deadline(&mut self, now_ms: f64) -> bool {
        let Some(next) = self.next else {
            return false;
        };
        if self.due_in(now_ms) != Some(0.0) {
            return false;
        }
        if self.concealed_in_a_row >= MAX_CONCEALED {
            self.silent = true;
            return false;
        }
        self.concealed_in_a_row += 1;
        self.stats.concealed += 1;
        self.concealed = Some(next);
        self.next = Some(next.wrapping_add(1));
        self.given += self.frame_ms;
        true
    }

    /// A line for the log: the buffer size and the stream's statistics.
    pub fn note(&self) -> String {
        let s = self.stats;
        format!(
            "buffer {:.0} ms, {} packets, {} lost and {} late concealed, {} came late, {} underruns",
            self.target, s.packets, s.lost, s.concealed, s.late, s.underruns
        )
    }
}

#[cfg(test)]
mod tests;
