// SPDX-License-Identifier: AGPL-3.0-only
//! The latest acknowledgement sent again while the link brings nothing, so
//! that one that never reached the sender cannot hold the link.
//!
//! A sender sends no frame while as many as its window allows wait for
//! their acknowledgement (spec §4.3), and on a still screen it sends an
//! empty frame every 50 ms. A link that brings nothing for [`AGAIN_MS`]
//! therefore has a sender that waits, most likely for acknowledgements: a
//! tablet's page had acknowledged the 3 frames its sender waited for, and
//! nothing came for 1.6 s, until the page opened a new link. An `Ack` is
//! cumulative and a sender ignores one it already has (spec §5.12), so
//! sending the latest again is harmless, and the sender goes on as soon as
//! it reaches it. It goes again every [`AGAIN_MS`] while the silence lasts.

// Used by the link, which only a browser builds.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// How long the link may bring nothing, in milliseconds, before the latest
/// acknowledgement goes again: some 6 of a still screen's empty frames,
/// well above a Wi-Fi's usual round trip.
pub(crate) const AGAIN_MS: f64 = 300.0;

/// The latest acknowledgement of the link, and when it last went.
#[derive(Debug, Default)]
pub(crate) struct AckAgain {
    /// Output, frame and the frame's `sent_us`, as acknowledged.
    latest: Option<(u16, u64, u64)>,
    sent_at: f64,
    /// Times it went again since data last arrived.
    again: u32,
}

impl AckAgain {
    /// Frame `seq` of `output`, sent at `sent_us`, was acknowledged at `now`.
    pub(crate) fn acknowledged(&mut self, (output, seq, sent_us): (u16, u64, u64), now: f64) {
        self.latest = Some((output, seq, sent_us));
        self.sent_at = now;
    }

    /// Data arrived: the silence ended. Returns how many times the latest
    /// acknowledgement went again in it, and which frame it was, if it did.
    pub(crate) fn arrived(&mut self) -> Option<(u32, u64)> {
        let again = std::mem::take(&mut self.again);
        let (_, seq, _) = self.latest?;
        (again > 0).then_some((again, seq))
    }

    /// The acknowledgement to send again at `now`, data having last arrived
    /// at `arrived` (0 before the first): the latest, once the link brought
    /// nothing for [`AGAIN_MS`] and it did not go in that time.
    pub(crate) fn due(&mut self, now: f64, arrived: f64) -> Option<(u16, u64, u64)> {
        let latest = self.latest?;
        if arrived <= 0.0 || now - arrived < AGAIN_MS || now - self.sent_at < AGAIN_MS {
            return None;
        }
        self.sent_at = now;
        self.again += 1;
        Some(latest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_ack_goes_again_while_nothing_arrives() {
        let mut a = AckAgain::default();
        // Nothing acknowledged yet: nothing to send.
        assert_eq!(a.due(5_000.0, 1_000.0), None);
        a.acknowledged((0, 3109, 77), 1_000.0);
        // Data arrives every 50 ms: never again.
        assert_eq!(a.due(1_100.0, 1_050.0), None);
        // Silent since 1 050: not before 300 ms of it.
        assert_eq!(a.due(1_300.0, 1_050.0), None);
        assert_eq!(a.due(1_350.0, 1_050.0), Some((0, 3109, 77)));
        // Then every 300 ms while the silence lasts.
        assert_eq!(a.due(1_500.0, 1_050.0), None);
        assert_eq!(a.due(1_650.0, 1_050.0), Some((0, 3109, 77)));
        assert_eq!(a.arrived(), Some((2, 3109)), "said once data comes");
        assert_eq!(a.arrived(), None);
        // A link with nothing arrived yet waits for its first data.
        let mut a = AckAgain::default();
        a.acknowledged((0, 1, 0), 0.0);
        assert_eq!(a.due(10_000.0, 0.0), None);
    }
}
