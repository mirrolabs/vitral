// SPDX-License-Identifier: AGPL-3.0-only
//! Removing individual virtual displays when a device is turned off,
//! switches to mirroring, is forgotten, or stays disconnected past the brief
//! reconnect grace window.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use vitral_sender::reap::DeviceScreen;
use vitral_sender::split::Extra;

use super::running::Running;
use super::PROGRAM;
use crate::place::Place;

/// How long a disconnected device's virtual display stays plugged in so page
/// reloads or short Wi-Fi drops do not rearrange desktop windows. After this
/// grace period, the virtual display is automatically removed.
pub(super) const IDLE_REMOVE_AFTER: Duration = Duration::from_secs(15);

/// Tears down and unplugs every virtual display owned by `device` (main + extra).
pub(super) fn remove_device(
    device: &str,
    added: &mut HashMap<String, Running>,
    extra: &mut Extra<Running>,
) -> bool {
    // The user's own main display first, before Windows picks one.
    crate::primary::give_back(device);
    let mut removed = false;
    for screen in extra.remove_device(device) {
        screen.close(true);
        removed = true;
    }
    if let Some(main) = added.remove(device) {
        main.close(true);
        removed = true;
    }
    removed
}

/// Tears down and unplugs every virtual display owned by `device` (main + extra)
/// and clears any remembered windows for it.
pub(super) fn forget_and_remove(
    device: &str,
    added: &mut HashMap<String, Running>,
    extra: &mut Extra<Running>,
) -> bool {
    if let Some(desk) = crate::bring::desk() {
        desk.forget_device(device);
    }
    remove_device(device, added, extra)
}

/// Schedules restoring remembered windows of `(device, place)` onto `place_ref`.
pub(super) fn restore_when_ready(device: &str, place: usize, place_ref: &Arc<Place>) {
    if let Some(desk) = crate::bring::desk() {
        let p = Arc::clone(place_ref);
        desk.restore_when_ready(device, place, Arc::new(move || Some(p.name())));
    }
}

/// Automatically unplugs virtual displays whose devices have been disconnected
/// continuously for at least [`IDLE_REMOVE_AFTER`], remembering their open
/// windows first so they move back on reconnect.
pub(super) fn reap_idle(
    added: &mut HashMap<String, Running>,
    extra: &mut Extra<Running>,
    now: Instant,
) {
    vitral_sender::reap::reap_idle(
        PROGRAM,
        added,
        extra,
        now,
        IDLE_REMOVE_AFTER,
        // A device gone gives the main display back at once.
        crate::primary::give_back,
        |device, added, extra| {
            if let Some(desk) = crate::bring::desk() {
                if let Some(main) = added.get(device) {
                    desk.remember_monitor(device, 0, Some(&main.place.name()));
                }
                for (place, screen) in extra.of_with_place(device) {
                    desk.remember_monitor(device, place, Some(&screen.place.name()));
                }
            }
            remove_device(device, added, extra);
        },
    );
}

impl DeviceScreen for Running {
    fn idle_for(&mut self, now: Instant) -> Option<Duration> {
        Running::idle_for(self, now)
    }

    fn unused(&self) -> bool {
        Running::unused(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_grace_period_tolerates_reloads_and_reaps_powered_off_screens() {
        assert!(IDLE_REMOVE_AFTER >= Duration::from_secs(10));
        assert!(IDLE_REMOVE_AFTER <= Duration::from_secs(30));
    }
}
