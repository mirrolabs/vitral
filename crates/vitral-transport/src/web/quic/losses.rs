// SPDX-License-Identifier: AGPL-3.0-only
//! QUIC's congestion control, told losses of a Wi-Fi from losses of a
//! queue: Cubic, the default, halves what it sends at each loss, and a
//! Wi-Fi that loses one packet in a hundred at random kept its window at a
//! few kilobytes, a fraction of what the air carried. A loss while the
//! round trip stands at its shortest is not a queue's: the window keeps its
//! size. A loss while the round trip has grown, as a queue makes it, and
//! persistent congestion, go to Cubic as they would. This is how TCP Veno
//! (Fu and Liew, 2003) tells random losses from congestive ones, by the
//! backlog a round trip above its base says. The sender's own rate
//! (`vitral-sender`, `rate.rs`) keeps the queue short by the delay alone.

use std::any::Any;
use std::sync::Arc;
use std::time::{Duration, Instant};

use quinn_proto::RttEstimator;
use wtransport::quinn::congestion::{
    Controller, ControllerFactory, ControllerMetrics, CubicConfig,
};

/// How far above its shortest the smoothed round trip may be, at least,
/// for a loss to be the Wi-Fi's rather than a queue's: a few milliseconds
/// of jitter, or a quarter of the shortest on a longer path.
const JITTER: Duration = Duration::from_millis(5);

/// True if a loss with the round trip at `smoothed` against its shortest,
/// `shortest`, is a queue's.
pub(crate) fn queue_lost(smoothed: Duration, shortest: Duration) -> bool {
    smoothed > shortest + JITTER.max(shortest / 4)
}

/// Builds the controller of every link.
#[derive(Debug, Default)]
pub(crate) struct Tolerant {
    cubic: Arc<CubicConfig>,
}

impl ControllerFactory for Tolerant {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        Box::new(Losses {
            cubic: Arc::clone(&self.cubic).build(now, mtu),
            round_trip: None,
            forgiven: 0,
        })
    }
}

/// Cubic, with the losses of a Wi-Fi left out.
struct Losses {
    cubic: Box<dyn Controller>,
    /// The smoothed and shortest round trips at the last acknowledgement.
    round_trip: Option<(Duration, Duration)>,
    /// Losses left out, for the log.
    forgiven: u64,
}

impl Controller for Losses {
    fn on_sent(&mut self, now: Instant, bytes: u64, last: u64) {
        self.cubic.on_sent(now, bytes, last);
    }

    fn on_ack(
        &mut self,
        now: Instant,
        sent: Instant,
        bytes: u64,
        limited: bool,
        rtt: &RttEstimator,
    ) {
        self.round_trip = Some((rtt.get(), rtt.min()));
        self.cubic.on_ack(now, sent, bytes, limited, rtt);
    }

    fn on_end_acks(&mut self, now: Instant, in_flight: u64, limited: bool, largest: Option<u64>) {
        self.cubic.on_end_acks(now, in_flight, limited, largest);
    }

    fn on_congestion_event(&mut self, now: Instant, sent: Instant, persistent: bool, lost: u64) {
        let queue = self
            .round_trip
            .is_none_or(|(smoothed, shortest)| queue_lost(smoothed, shortest));
        if persistent || queue {
            self.cubic.on_congestion_event(now, sent, persistent, lost);
        } else {
            self.forgiven += 1;
        }
    }

    fn on_mtu_update(&mut self, mtu: u16) {
        self.cubic.on_mtu_update(mtu);
    }

    fn window(&self) -> u64 {
        self.cubic.window()
    }

    fn metrics(&self) -> ControllerMetrics {
        self.cubic.metrics()
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(Losses {
            cubic: self.cubic.clone_box(),
            round_trip: self.round_trip,
            forgiven: self.forgiven,
        })
    }

    fn initial_window(&self) -> u64 {
        self.cubic.initial_window()
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loss_is_a_queues_only_once_the_round_trip_has_grown() {
        let ms = Duration::from_millis;
        // A Wi-Fi at 11 ms that lost a packet at 13 ms: its own.
        assert!(!queue_lost(ms(13), ms(11)));
        // At 20 ms, a queue holds 9 ms of packets.
        assert!(queue_lost(ms(20), ms(11)));
        // On a 100 ms path, a quarter of it is jitter.
        assert!(!queue_lost(ms(120), ms(100)));
        assert!(queue_lost(ms(130), ms(100)));
    }
}
