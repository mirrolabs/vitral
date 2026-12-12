// SPDX-License-Identifier: AGPL-3.0-only
//! When to call the extension's `WatchCursor`, and whether its datagrams are current.
//!
//! GNOME Shell disables its extensions while the screen is locked, and the
//! extension forgets its watchers when disabled. Nothing tells the listener:
//! the datagrams stop. The extension sends a datagram at once on each
//! `WatchCursor`, so calling it again after [`REWATCH`] of silence serves as a
//! heartbeat. A refused or failed call ends the subscription, and the listener
//! calls again every [`REWATCH`] until the extension answers.

use std::time::{Duration, Instant};

/// Silence after which `WatchCursor` is called again, and the interval between
/// calls while the extension does not answer.
pub(crate) const REWATCH: Duration = Duration::from_secs(3);
/// Silence after which the extension's positions are no longer current.
///
/// Longer than two [`REWATCH`] periods, so that one lost datagram does not
/// switch the cursor's source back and forth.
pub(crate) const STALE: Duration = Duration::from_secs(7);

/// The subscription to the extension's cursor datagrams.
#[derive(Debug, Default)]
pub(crate) struct Watch {
    /// The last `WatchCursor` call succeeded.
    subscribed: bool,
    /// When `WatchCursor` was last called.
    called: Option<Instant>,
    /// When the last datagram arrived since the subscription began.
    heard: Option<Instant>,
}

impl Watch {
    /// True when `WatchCursor` is to be called at `now`.
    ///
    /// Unsubscribed, every [`REWATCH`]. Subscribed, once neither a call nor a
    /// datagram happened for [`REWATCH`].
    pub(crate) fn due(&self, now: Instant) -> bool {
        let quiet =
            |t: Option<Instant>| t.is_none_or(|t| now.saturating_duration_since(t) >= REWATCH);
        quiet(self.called) && (!self.subscribed || quiet(self.heard))
    }

    /// Records the result of a `WatchCursor` call made at `now`.
    ///
    /// Returns true when the call starts a subscription, so that the listener
    /// forgets what it last sent and fetched.
    pub(crate) fn called(&mut self, ok: bool, now: Instant) -> bool {
        let started = ok && !self.subscribed;
        self.called = Some(now);
        self.subscribed = ok;
        if !ok {
            self.heard = None;
        }
        started
    }

    /// Records a datagram that arrived at `now`.
    pub(crate) fn heard(&mut self, now: Instant) {
        self.heard = Some(now);
    }

    /// True while the last `WatchCursor` call succeeded.
    pub(crate) fn subscribed(&self) -> bool {
        self.subscribed
    }

    /// True while the extension's positions are current at `now`.
    pub(crate) fn live(&self, now: Instant) -> bool {
        self.subscribed
            && self
                .heard
                .is_some_and(|t| now.saturating_duration_since(t) < STALE)
    }
}
