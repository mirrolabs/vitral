// SPDX-License-Identifier: AGPL-3.0-only
//! Requests to read the whole monitor again while its picture settles.
//!
//! A recorder that hands over pictures only when the screen changes, such as
//! Windows Graphics Capture, gives nothing more once the screen is still. A
//! picture recorded before the system drew the monitor, such as the blank
//! first picture of a virtual monitor just added, or changes dropped while no
//! receiver was shown the screen, would then stay on a device until the next
//! change. A sender with such a recorder asks it to read the whole monitor
//! again for a while after a receiver arrives or the monitor's mode, scale or
//! place changes; only what differs goes to the devices. A sender whose
//! recorder takes every picture, as PipeWire's does, never asks.

//!
//! The areas such a recorder is told changed leave some out while windows
//! are rearranged: the system animates a window that is minimized, restored
//! or moved, and draws its shadow, outside what it says changed. For
//! [`LIST_SETTLES`] after any change of the window list the recorder compares
//! whole pictures instead ([`Latest::list_changed`]).

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::Latest;

/// How long after a change of the window list the areas the system says
/// changed are not trusted: its animations last 200 to 300 ms, and a list
/// may come a picture or two after the change it tells of.
pub(crate) const LIST_SETTLES: Duration = Duration::from_secs(1);

/// What wakes the recorder when a read is asked.
pub(super) type Waker = Arc<dyn Fn() + Send + Sync>;

impl Latest {
    /// Asks the recorder to read the whole monitor again for a while, from
    /// now.
    pub fn settle(&self) {
        self.settles.fetch_add(1, Ordering::Relaxed);
        self.wake_recorder();
    }

    /// Asks the recorder to read the whole monitor again for a while once
    /// no such request has come for a moment: at the end of a window's
    /// drag, not at each of its steps.
    pub fn settle_later(&self) {
        self.settles_later.fetch_add(1, Ordering::Relaxed);
        self.wake_recorder();
    }

    /// How many times [`Latest::settle_later`] was asked since the start.
    pub fn settles_later(&self) -> u64 {
        self.settles_later.load(Ordering::Relaxed)
    }

    /// Has `wake` called at each request to read the monitor again, in
    /// place of any set before: the recorder's thread then need not poll.
    ///
    /// `wake` is called by whichever thread asks, which may hold this
    /// screen's picture: it must not wait for a lock a reader of the picture
    /// holds.
    pub fn on_settle(&self, wake: impl Fn() + Send + Sync + 'static) {
        *crate::lock(&self.settle_waker) = Some(Arc::new(wake));
    }

    fn wake_recorder(&self) {
        let waker = crate::lock(&self.settle_waker).clone();
        if let Some(wake) = waker {
            wake();
        }
    }

    /// True if the window list changed within the last second: a window
    /// left it, entered it, moved or took another size. The recorder then
    /// compares whole pictures.
    pub fn list_changed(&self) -> bool {
        self.list_changed_at(Instant::now())
    }

    pub(crate) fn list_changed_at(&self, now: Instant) -> bool {
        crate::lock(&self.listed_anew)
            .is_some_and(|at| now.saturating_duration_since(at) < LIST_SETTLES)
    }

    /// How many times [`Latest::settle`] was asked since the start: a recorder
    /// that sees the count grow reads the monitor again.
    pub fn settles(&self) -> u64 {
        self.settles.load(Ordering::Relaxed)
    }
}
