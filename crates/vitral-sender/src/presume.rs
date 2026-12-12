// SPDX-License-Identifier: AGPL-3.0-only
//! Frames taken as received when their acknowledgements stop coming while
//! QUIC carries all the link sends.
//!
//! Over WebTransport, a phone's acknowledgements of its last frames
//! sometimes never came, though the page had written them and QUIC had
//! delivered every byte the sender sent: nothing at all came from the page
//! for 2.7 s, its input neither. The sender, with its frames in flight
//! unacknowledged, sent no more; the page, hearing nothing, opened a new
//! link, and the screen stood still for 2.5 s. The stream is reliable: a
//! frame QUIC takes reaches the page while the link lives. So once nothing
//! came from the receiver for [`AFTER`] and QUIC took all the link was
//! given, the frames sent are taken as received and the next ones go as
//! they come, for [`UNTIL`] at most. An acknowledgement that comes later is
//! one already counted ([`crate::incoming`]).

use std::time::Duration;

use crate::{ConnectedReceiver, Result};

/// How long nothing may be heard from the receiver before the frames that
/// QUIC took are taken as received:
/// well above a Wi-Fi round trip at its worst seen (0.4 s), below the 1.5 s
/// after which a page opens a new link.
pub(crate) const AFTER: Duration = Duration::from_millis(700);
/// How long nothing may have been heard from the receiver for its frames
/// to be taken as received still: no longer than a page waits before it
/// opens a new link. Where its browser stopped taking what the link
/// carries both ways, as a phone's did for seconds while a finger dragged,
/// frames sent on for 3 s piled up 6 to 22 MB behind it; a phone gone to
/// sleep says nothing either, and is let go once acknowledgements are due
/// for [`crate::SILENT`] after this.
pub(crate) const UNTIL: Duration = Duration::from_millis(1500);

/// True if frames waiting for acknowledgement from a receiver last heard
/// from `heard` ago are taken as received, over a WebTransport link
/// (`quic`) whose QUIC took all it was given (`waiting` 0 bytes). A
/// receiver answers every frame within a round trip, and a still screen
/// sends one every 50 ms: heard from no sooner than [`AFTER`], its
/// acknowledgements stopped. From then on each frame goes as soon as QUIC
/// took the last, not one burst every [`AFTER`]: one let three frames go
/// in each 0.7 s, which still looked like a freeze.
pub(crate) fn presumed(heard: Duration, waiting: usize, quic: bool) -> bool {
    quic && waiting == 0 && (AFTER..UNTIL).contains(&heard)
}

impl ConnectedReceiver {
    /// Takes the frames of `output` as received if their acknowledgements
    /// stopped coming while QUIC took all the link sent ([`presumed`]), and
    /// says so in the log, with what QUIC says of the link.
    ///
    /// QUIC's account here and in the line of a link that stops answering
    /// ([`Self::check_answering`]) are two moments of one silence: what came
    /// from the browser between them says where its messages stopped.
    pub(crate) fn presume_delivered(&mut self, output: u16) -> Result<()> {
        let Some((sent, acked)) = self.engine.frame_seqs(output) else {
            return Ok(());
        };
        // Not before the first acknowledgement: a first picture of a
        // megabyte or more may take seconds to arrive.
        if sent == acked || !self.liveness.answered {
            return Ok(());
        }
        let heard = self.timing.last_heard.elapsed();
        // A WebTransport link, which QUIC carries.
        let quic = self.uses_cursor_datagrams();
        if !presumed(heard, self.writer.waiting(), quic) {
            return Ok(());
        }
        let link = self
            .writer
            .describe()
            .map_or(String::new(), |d| format!("; {d}"));
        eprintln!(
            "link: {}: nothing heard for {} ms though QUIC took all the link sent: \
             frames {}..={sent} are taken as received{link}",
            self.name,
            heard.as_millis(),
            acked + 1,
        );
        self.engine.acknowledge(output, sent)?;
        self.pacing.in_flight.acked(output, sent);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn delivered_frames_are_taken_as_received_once_acknowledgements_stop() {
        // A stall: nothing heard for 1 s, 0 KB waiting.
        assert!(presumed(MS(1000), 0, true));
        assert!(presumed(AFTER, 0, true));
        // A round trip, even a long one: not yet.
        assert!(!presumed(MS(400), 0, true));
        // Bytes QUIC has not taken: the network does not carry them.
        assert!(!presumed(MS(2700), 64 * 1024, true));
        // Another kind of link.
        assert!(!presumed(MS(2700), 0, false));
        // Nothing heard for 1.5 s: a page that opens a new link, or a phone
        // asleep, let go as before.
        assert!(!presumed(UNTIL, 0, true));
        assert!(!presumed(MS(2700), 0, true));
    }
}
