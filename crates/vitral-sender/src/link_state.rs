// SPDX-License-Identifier: AGPL-3.0-only
//! What a [`crate::ConnectedReceiver`] keeps of its link: its clocks, what
//! paces its frames, and whether the receiver answers.

use std::cell::Cell;
use std::time::Instant;

use crate::{flow, inflight, rate};

/// When things happened on the link.
pub(crate) struct Timing {
    /// Time base of the frame timestamps sent to this receiver.
    pub(crate) clock: Instant,
    /// When a frame last went.
    pub(crate) sent: Instant,
    /// Since when an answer is due: when the receiver last sent anything,
    /// or, if later, when a frame went while none waited for its
    /// acknowledgement.
    pub(crate) answer_due_since: Instant,
    /// When the receiver last sent anything.
    pub(crate) last_heard: Instant,
}

impl Timing {
    /// Every clock starting now.
    pub(crate) fn starting_now() -> Self {
        let now = Instant::now();
        Self {
            clock: now,
            sent: now,
            answer_due_since: now,
            last_heard: now,
        }
    }
}

/// What sizes and paces the frames.
pub(crate) struct Pacing {
    /// The round trips that size the frames in flight ([`flow`]).
    pub(crate) flow: flow::Window,
    /// The bytes of the frames not acknowledged yet ([`inflight`]).
    pub(crate) in_flight: inflight::InFlight,
    /// The bytes a second frames may carry ([`rate`]), shared by the parts
    /// of a split link ([`rate::Shared`]).
    pub(crate) rate: rate::Shared,
    /// The frames a second the screen changes at most.
    pub(crate) frame_rate: Cell<u32>,
    /// Whether nothing waits to go after the next frame ([`rate`]).
    pub(crate) source_limited: bool,
}

impl Default for Pacing {
    fn default() -> Self {
        Self {
            flow: flow::Window::default(),
            in_flight: inflight::InFlight::default(),
            rate: rate::Shared::default(),
            frame_rate: Cell::new(60),
            source_limited: true,
        }
    }
}

/// Whether the receiver answers.
#[derive(Default)]
pub(crate) struct Liveness {
    /// Whether the receiver acknowledged a frame yet.
    pub(crate) answered: bool,
    /// Since when it has been silent, once that was said in the log.
    pub(crate) quiet_since: Option<Instant>,
}
