// SPDX-License-Identifier: AGPL-3.0-only
//! Remembering which windows sat on a device's virtual monitor when it timed
//! out after disconnect, and moving them back when that device reconnects.
//!
//! Windows are recorded topmost/most-recently-used first (the order
//! [`Desktop::windows`] returns) right before an idle virtual monitor is
//! closed, and moved back in reverse order so the window that was on top ends
//! up active again. Explicit user actions that tear down a device's screen
//! (`off`, `unplug`, `forget`, or switching to mirror) clear its remembered
//! windows instead.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use super::{Desktop, Monitor, Monitored, Window};

/// How long a reconnected screen has to expose its monitor before giving up
/// on restoring its remembered windows. GNOME registers virtual `Meta-N`
/// connectors asynchronously once PipeWire starts streaming.
pub(super) const RESTORE_WITHIN: Duration = Duration::from_secs(15);

/// A device's virtual screen slot: `(device fingerprint, place)` where
/// `place == 0` is its main screen and `1, 2, ...` are extra split screens.
pub(super) type Slot = (String, usize);

/// A pending restoration waiting for a reconnected or rescaled screen's monitor
/// key to settle and appear in the desktop's monitor list.
struct Pending {
    slot: Slot,
    monitor: Monitored,
    not_before: Instant,
    deadline: Instant,
    /// When true (disconnect/reconnect), skip windows the user moved onto
    /// another device's monitor; when false (live scale/primary reconfig),
    /// return every window Mutter displaced back to its exact monitor.
    respect_owned: bool,
}

/// A restoration ready to execute against the live desktop: the slot, its
/// resolved monitor key, and the saved window keys (topmost first).
pub(super) struct Ready {
    pub slot: Slot,
    pub monitor: String,
    pub keys: Vec<u64>,
    pub respect_owned: bool,
}

/// Outcome of attempting to restore one [`Ready`] slot.
pub(super) enum Outcome {
    /// Windows were restored (or none needed moving); forget the slot.
    Done { restored: usize },
    /// The monitor was not ready yet; keep retrying until its deadline.
    Retry,
}

/// Per-device remembered windows and pending reconnect restorations.
#[derive(Default)]
pub(super) struct Remember {
    /// Saved desktop window keys (`Window::key`), topmost first, per slot.
    saved: HashMap<Slot, Vec<u64>>,
    /// Restorations waiting for a newly created virtual monitor to appear.
    pending: Vec<Pending>,
}

impl Remember {
    /// Saves the live non-minimized, non-elevated windows currently on
    /// `monitor` for `(device, place)`.
    ///
    /// If a previous restoration for the same slot was still pending (the
    /// device disconnected again before its new monitor finished appearing),
    /// the pending entry is cancelled without discarding the earlier saved
    /// windows. Returns the number of saved windows if anything was kept.
    pub(super) fn save(
        &mut self,
        device: &str,
        place: usize,
        monitor: &str,
        windows: &[Window],
    ) -> usize {
        let slot = (device.to_owned(), place);
        let had_pending = self.cancel_pending(&slot);
        let keys: Vec<u64> = windows
            .iter()
            .filter(|w| !w.minimized && !w.elevated && w.monitor.as_deref() == Some(monitor))
            .map(|w| w.key)
            .collect();
        if keys.is_empty() {
            if !had_pending {
                self.saved.remove(&slot);
            }
            return self.saved.get(&slot).map_or(0, Vec::len);
        }
        let count = keys.len();
        self.saved.insert(slot, keys);
        count
    }

    /// Schedules restoration for `(device, place)` onto `monitor` if any
    /// windows were remembered for that slot. Returns `true` if scheduled.
    #[cfg(test)]
    pub(super) fn schedule(
        &mut self,
        device: &str,
        place: usize,
        monitor: Monitored,
        now: Instant,
    ) -> bool {
        self.schedule_after(device, place, monitor, now, Duration::ZERO)
    }

    /// Like [`Self::schedule`], waiting at least `delay` before inspecting the
    /// desktop so a live display reconfiguration (such as scaling a virtual
    /// monitor in Mutter) finishes moving windows before restoration runs.
    pub(super) fn schedule_after(
        &mut self,
        device: &str,
        place: usize,
        monitor: Monitored,
        now: Instant,
        delay: Duration,
    ) -> bool {
        let slot = (device.to_owned(), place);
        if !self.saved.contains_key(&slot) {
            return false;
        }
        self.cancel_pending(&slot);
        let not_before = now + delay;
        self.pending.push(Pending {
            slot,
            monitor,
            not_before,
            deadline: not_before + RESTORE_WITHIN,
            respect_owned: delay.is_zero(),
        });
        true
    }

    /// Soonest remaining delay for any pending delayed restoration, if any.
    pub(super) fn next_due(&self, now: Instant) -> Option<Duration> {
        self.pending
            .iter()
            .filter_map(|p| p.not_before.checked_duration_since(now))
            .filter(|d| !d.is_zero())
            .min()
    }

    /// Cancels any pending restoration for `(device, place)` without wiping
    /// previously saved windows (used if the screen closed before its monitor
    /// ever resolved).
    pub(super) fn cancel(&mut self, device: &str, place: usize) {
        self.cancel_pending(&(device.to_owned(), place));
    }

    /// Clears all remembered windows and pending restorations for `device`
    /// (all screen places).
    pub(super) fn forget(&mut self, device: &str) {
        self.saved.retain(|(d, _), _| d != device);
        self.pending.retain(|p| p.slot.0 != device);
    }

    /// True if any restoration is waiting to run.
    #[cfg(test)]
    pub(super) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Drops expired pending entries and returns those whose monitor key has
    /// resolved by `now`.
    pub(super) fn take_ready(&mut self, now: Instant) -> Vec<Ready> {
        if self.pending.is_empty() {
            return Vec::new();
        }
        self.pending.retain(|p| now < p.deadline);
        let mut ready = Vec::new();
        for p in &self.pending {
            if now < p.not_before {
                continue;
            }
            let Some(monitor) = (p.monitor)() else {
                continue;
            };
            let Some(keys) = self.saved.get(&p.slot) else {
                continue;
            };
            ready.push(Ready {
                slot: p.slot.clone(),
                monitor,
                keys: keys.clone(),
                respect_owned: p.respect_owned,
            });
        }
        ready
    }

    /// Completes a restoration that succeeded (or had nothing left to move).
    pub(super) fn finish(&mut self, slot: &Slot) {
        self.cancel_pending(slot);
        self.saved.remove(slot);
    }

    fn cancel_pending(&mut self, slot: &Slot) -> bool {
        let before = self.pending.len();
        self.pending.retain(|p| p.slot != *slot);
        self.pending.len() != before
    }
}

/// Runs one [`Ready`] restoration against `desktop` using a fresh snapshot of
/// `monitors` and `windows`, skipping windows that were closed, minimized,
/// elevated, already on `ready.monitor`, or sitting on another device's owned
/// virtual monitor (`owned`).
///
/// Moves windows in reverse order (bottom-most first, topmost last) so
/// activation leaves the previously topmost window on top.
pub(super) fn apply(
    desktop: &dyn Desktop,
    ready: &Ready,
    monitors: &[Monitor],
    windows: &[Window],
    owned: &BTreeSet<String>,
) -> Outcome {
    if !monitors.iter().any(|m| m.key == ready.monitor) {
        return Outcome::Retry;
    }
    let targets: Vec<u64> = ready
        .keys
        .iter()
        .rev()
        .copied()
        .filter(|&key| {
            let Some(w) = windows.iter().find(|w| w.key == key) else {
                return false;
            };
            if w.minimized || w.elevated {
                return false;
            }
            match w.monitor.as_deref() {
                Some(m) if m == ready.monitor => false,
                Some(m) if ready.respect_owned && owned.contains(m) => false,
                _ => true,
            }
        })
        .collect();
    if targets.is_empty() {
        return Outcome::Done { restored: 0 };
    }
    let mut restored = 0usize;
    let mut errors = 0usize;
    for key in targets {
        match desktop.bring(key, &ready.monitor) {
            Ok(()) => restored += 1,
            Err(_) => errors += 1,
        }
    }
    if restored == 0 && errors > 0 {
        return Outcome::Retry;
    }
    Outcome::Done { restored }
}

/// Saves live windows on `monitor` for `(device, place)`, or cancels pending
/// restore if `monitor` never resolved.
pub(super) fn save_live(
    remember: &mut Remember,
    device: &str,
    place: usize,
    monitor: Option<&str>,
    windows: Option<&[Window]>,
) -> usize {
    let Some(monitor) = monitor else {
        remember.cancel(device, place);
        return 0;
    };
    let Some(windows) = windows else {
        return 0;
    };
    remember.save(device, place, monitor, windows)
}

/// Completes finished restorations, logging how many windows moved back.
/// Returns `true` if at least one window was moved.
pub(super) fn finish_all(
    program: &str,
    remember: &mut Remember,
    done: Vec<(Slot, String, usize)>,
) -> bool {
    let mut moved = false;
    for (slot, monitor, restored) in done {
        remember.finish(&slot);
        if restored > 0 {
            say!(
                program,
                "restored {restored} window(s) to {monitor} for device {}",
                slot.0
            );
            moved = true;
        }
    }
    moved
}

/// Reads live windows from `desktop` when `monitor` is known (outside locks).
pub(super) fn fetch_windows(desktop: &dyn Desktop, monitor: Option<&str>) -> Option<Vec<Window>> {
    monitor.and_then(|_| {
        let _ = desktop.monitors();
        desktop.windows().ok()
    })
}

/// Saves fetched windows on `monitor` into `remember`, logging when kept.
pub(super) fn record_live(
    program: &str,
    remember: &mut Remember,
    device: &str,
    place: usize,
    monitor: Option<&str>,
    windows: Option<&[Window]>,
) {
    let count = save_live(remember, device, place, monitor, windows);
    if let (Some(m), true) = (monitor, count > 0) {
        say!(
            program,
            "remembered {count} window(s) from {m} for device {device}"
        );
    }
}

/// Runs all `ready` restorations against `desktop` using a fresh snapshot of
/// monitors and windows, returning `(slot, monitor, restored_count)` for each
/// slot that finished.
pub(super) fn run_all(
    desktop: &dyn Desktop,
    ready: &[Ready],
    owned: &BTreeSet<String>,
) -> Vec<(Slot, String, usize)> {
    let (Ok(monitors), Ok(windows)) = (desktop.monitors(), desktop.windows()) else {
        return Vec::new();
    };
    ready
        .iter()
        .filter_map(
            |item| match apply(desktop, item, &monitors, &windows, owned) {
                Outcome::Done { restored } => {
                    Some((item.slot.clone(), item.monitor.clone(), restored))
                }
                Outcome::Retry => None,
            },
        )
        .collect()
}

#[cfg(test)]
mod tests;
