// SPDX-License-Identifier: AGPL-3.0-only
//! Keeping a quiet link alive: while the screen does not change, an empty
//! frame goes every [`KEEP_ALIVE`], which the receiver acknowledges like any
//! other. A receiver that stops answering (a phone gone to sleep, a device
//! off the network) is then seen within [`crate::SILENT`] even on a still
//! screen, and the application says at once that it left.
//!
//! The frames also keep Wi-Fi awake. A phone's radio dozes after a moment
//! without traffic, and its access point then holds what comes for it until
//! it wakes, up to a few hundred milliseconds later: the first pictures of a
//! menu opened on a still screen would arrive late. A few dozen bytes each
//! way every [`KEEP_ALIVE`] keep it listening.
//!
//! A still screen is also when tiles faded roughly while it changed get
//! their exact pixels, once they settled
//! ([`vitral_engine::Engine::refine`]).

use std::time::{Duration, Instant};

use vitral_transport::MessageWriter;

use crate::{ConnectedReceiver, Result, SILENT, SILENT_AT_FIRST};

/// How long a link may go without a frame: shorter than a Wi-Fi radio's
/// wait before it dozes.
pub const KEEP_ALIVE: Duration = Duration::from_millis(50);
/// How long an unacknowledged frame may wait before cursor updates are held:
/// flooding cursor moves across a stalled link keeps the receiver's read
/// watchdog reset and delays its recovery until [`SILENT`]. Kept well above
/// normal Wi-Fi RTT (~20-60 ms) yet short enough not to add a full second to
/// stalled-stream recovery.
pub(crate) const CURSOR_HOLD: Duration = Duration::from_millis(300);
/// After this long without an answer, the wait is said in the log.
const QUIET: Duration = Duration::from_secs(2);

/// True once a frame has waited at least [`CURSOR_HOLD`] without an answer.
fn cursor_held_after(unacknowledged: u64, silent: Duration) -> bool {
    unacknowledged > 0 && silent >= CURSOR_HOLD
}

impl ConnectedReceiver {
    /// Sends an empty frame of `output` if none went for [`KEEP_ALIVE`] and
    /// every frame sent was acknowledged. `output` must have been
    /// configured. Not counted as a frame in the statistics.
    pub fn keep_alive(&mut self, output: u16) -> Result<()> {
        // Tiles faded roughly while they changed get their exact pixels once
        // they settle: a frame of its own.
        let now_us = self.timing.clock.elapsed().as_micros() as u64;
        if self.engine.refine(now_us)? {
            return self.commit(output, None);
        }
        if self.timing.sent.elapsed() < KEEP_ALIVE || self.engine.unacknowledged(output) > 0 {
            return Ok(());
        }
        self.timing.answer_due_since = Instant::now();
        self.timing.sent = Instant::now();
        let sent_us = self.timing.clock.elapsed().as_micros() as u64;
        for msg in self.engine.commit(output, sent_us)? {
            self.stats.bytes += self.writer.send(&msg)?;
        }
        self.writer.flush()?;
        Ok(())
    }

    /// True when cursor moves go over an unreliable WebTransport datagram lane
    /// rather than sharing the reliable video/frame stream.
    pub fn uses_cursor_datagrams(&self) -> bool {
        self.writer.has_cursor_datagram()
    }

    /// True while a frame of `output` has gone unanswered long enough that
    /// sending cursor updates would only mask a stalled link from the
    /// receiver's watchdog.
    pub fn cursor_held(&self, output: u16) -> bool {
        cursor_held_after(
            self.engine.unacknowledged(output),
            self.timing.answer_due_since.elapsed(),
        )
    }

    /// Fails if a frame of `output` waits for its acknowledgement and the
    /// receiver has said nothing for [`SILENT`] ([`SILENT_AT_FIRST`] until
    /// its first acknowledgement): it stopped answering, as a phone gone to
    /// sleep, and is let go, which closes its link, so that it connects
    /// again when it wakes. A silence longer than `QUIET` is said in the
    /// log, and so is its end.
    pub fn check_answering(&mut self, output: u16) -> Result<()> {
        self.presume_delivered(output)?;
        let waiting = self.engine.unacknowledged(output);
        if waiting == 0 {
            return Ok(());
        }
        let silent = self.timing.answer_due_since.elapsed();
        if silent > QUIET && self.liveness.quiet_since.is_none() {
            self.liveness.quiet_since = Some(self.timing.answer_due_since);
            let seqs = self
                .engine
                .frame_seqs(output)
                .map_or(String::new(), |(sent, acked)| {
                    format!(" (sent {sent}, acked {acked})")
                });
            let link = self
                .writer
                .describe()
                .map_or(String::new(), |d| format!("; {d}"));
            eprintln!(
                "link: {}: no answer for {:.1} s, {waiting} frames waiting{seqs}{link}",
                self.name,
                silent.as_secs_f32()
            );
        }
        let most = if self.liveness.answered {
            SILENT
        } else {
            SILENT_AT_FIRST
        };
        if silent > most {
            return Err("the receiver stopped answering".into());
        }
        Ok(())
    }

    /// Says in the log what the link held when it ended with frames of
    /// `output` unanswered: a page lets its link go after a silence shorter
    /// than `QUIET`, so that this is all the log says of the link's end.
    /// How long ago the receiver was last heard from (its input, its
    /// acknowledgements) tells a network that carried nothing either way
    /// from a sender waiting for acknowledgements that never came, and
    /// QUIC's account, packets lost and bytes waiting, says which.
    pub fn say_unanswered(&self, output: u16) {
        let waiting = self.engine.unacknowledged(output);
        if waiting == 0 {
            return;
        }
        eprintln!(
            "{}",
            unanswered(
                &self.name,
                waiting,
                self.engine.frame_seqs(output),
                self.timing.last_heard.elapsed(),
                self.writer.describe(),
            )
        );
    }

    /// The receiver acknowledged a frame: a silence said in the log ends.
    /// The first acknowledgement, of the first picture, is said with how
    /// long after the greeting it came and how the link fares: the log of
    /// the first picture says when it was handed to the link, this when
    /// the device had it whole.
    pub(crate) fn answered(&mut self) {
        if !self.liveness.answered {
            let link = self
                .writer
                .describe()
                .map_or(String::new(), |d| format!("; {d}"));
            eprintln!(
                "link: {}: first picture acknowledged {} ms after its greeting{link}",
                self.name,
                self.since_greeted().as_millis()
            );
        }
        self.liveness.answered = true;
        if let Some(since) = self.liveness.quiet_since.take() {
            eprintln!(
                "link: {}: answers again after {:.1} s",
                self.name,
                since.elapsed().as_secs_f32()
            );
        }
    }
}

/// The line that says a link of `name` ended with `waiting` frames
/// unanswered, the last sent and acknowledged, the receiver last heard from
/// `heard` ago, and what its transport said of it.
fn unanswered(
    name: &str,
    waiting: u64,
    seqs: Option<(u64, u64)>,
    heard: Duration,
    link: Option<String>,
) -> String {
    let seqs = seqs.map_or(String::new(), |(sent, acked)| {
        format!(" (sent {sent}, acked {acked})")
    });
    let link = link.map_or(String::new(), |d| format!("; {d}"));
    format!(
        "link: {name}: it ended with {waiting} frames unanswered{seqs}, the receiver last heard \
         from {} ms ago{link}",
        heard.as_millis()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_is_held_only_when_frames_go_unanswered_past_threshold() {
        assert!(!cursor_held_after(0, Duration::from_secs(10)));
        assert!(!cursor_held_after(
            1,
            CURSOR_HOLD - Duration::from_millis(1)
        ));
        assert!(cursor_held_after(1, CURSOR_HOLD));
        assert!(cursor_held_after(3, Duration::from_secs(5)));
    }

    #[test]
    fn a_link_that_ends_unanswered_says_what_it_held() {
        let line = unanswered(
            "phone",
            3,
            Some((917, 914)),
            Duration::from_millis(1580),
            Some("QUIC: round trip 30 ms".into()),
        );
        assert_eq!(
            line,
            "link: phone: it ended with 3 frames unanswered (sent 917, acked 914), the receiver \
             last heard from 1580 ms ago; QUIC: round trip 30 ms"
        );
    }
}
