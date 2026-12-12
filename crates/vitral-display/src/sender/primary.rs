// SPDX-License-Identifier: AGPL-3.0-only
//! A device's own virtual monitor as the desktop's primary display
//! (`primary DEVICE on|off`) on GNOME and KDE Plasma, with automatic restore
//! back to the user's original primary display as soon as the device leaves,
//! turns off, unplugs, switches to mirror, or when `vitral-display` exits.

use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use vitral_sender::bring::{Desk, Monitored};
use vitral_sender::gnome;

use super::desktop::Desktop;

/// Settle wait before returning windows Mutter swapped across monitors during
/// a live primary-display switch.
const PRIMARY_RESTORE_DELAY: Duration = Duration::from_millis(400);

/// The device whose virtual monitor currently holds primary, its connector,
/// the user's original primary monitor before it, and which desktop backend
/// handles restoring it at process exit.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Made {
    device: String,
    display: String,
    before: String,
    kde: bool,
}

static MADE: Mutex<Option<Made>> = Mutex::new(None);

/// Makes `target`'s monitor of `device` the primary display (`on`), or gives
/// primary back to the user's original monitor, keeping open windows on their
/// respective monitors when Mutter swaps monitor indices.
pub(super) fn set(
    desktop: &Desktop,
    device: &str,
    on: bool,
    target: Option<(String, Monitored)>,
    desk: Option<&Desk>,
) {
    let Some(kde) = backend_is_kde(desktop) else {
        return;
    };
    match (on, target) {
        (false, target) => {
            let pair = {
                let made = MADE.lock().unwrap_or_else(|e| e.into_inner());
                made.as_ref()
                    .filter(|m| m.device == device)
                    .map(|m| (m.display.clone(), m.before.clone()))
            };
            let Some((display, before)) = pair else {
                return;
            };
            let peer_slot = format!("primary:{before}");
            if let Some(d) = desk {
                d.remember_monitor(device, 0, Some(&display));
                d.remember_monitor(&peer_slot, 0, Some(&before));
            }
            give_back(desktop, device, desk);
            if let Some(d) = desk {
                let mon = target
                    .map(|(_, m)| m)
                    .unwrap_or_else(|| Arc::new(move || Some(display.clone())));
                d.restore_after(device, 0, mon, PRIMARY_RESTORE_DELAY);
                let peer_mon: Monitored = Arc::new(move || Some(before.clone()));
                d.restore_after(&peer_slot, 0, peer_mon, PRIMARY_RESTORE_DELAY);
            }
        }
        (true, None) => say!("device {device} has no monitor of its own to be the main display"),
        (true, Some((display, monitor))) => {
            let (before, peer) = {
                let made = MADE.lock().unwrap_or_else(|e| e.into_inner());
                let before = made
                    .as_ref()
                    .map(|m| m.before.clone())
                    .or_else(|| current_primary(kde));
                let peer = made
                    .as_ref()
                    .map(|m| m.display.clone())
                    .or_else(|| before.clone())
                    .filter(|p| p != &display);
                (before, peer)
            };
            let peer_slot = peer.as_ref().map(|p| format!("primary:{p}"));
            if let Some(d) = desk {
                d.remember_monitor(device, 0, Some(&display));
                if let (Some(slot), Some(p)) = (&peer_slot, &peer) {
                    d.remember_monitor(slot, 0, Some(p));
                }
            }
            let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
            let taken = take(&mut made, device, &display, before, kde, |name| {
                apply_primary(kde, name)
            });
            drop(made);
            if let Some(d) = desk {
                if taken.done {
                    d.restore_after(device, 0, monitor, PRIMARY_RESTORE_DELAY);
                    if let (Some(slot), Some(p)) = (peer_slot, peer) {
                        d.restore_after(
                            &slot,
                            0,
                            Arc::new(move || Some(p.clone())),
                            PRIMARY_RESTORE_DELAY,
                        );
                    }
                } else {
                    d.forget_device(device);
                    if let Some(slot) = &peer_slot {
                        d.forget_device(slot);
                    }
                }
                if let Some(from) = taken.from {
                    d.chose_primary(&from, false);
                }
                d.chose_primary(device, taken.done);
            }
            static AT_EXIT: Once = Once::new();
            AT_EXIT.call_once(|| vitral_sender::stdin::goodbye_at_exit(give_back_any));
        }
    }
}

/// Gives the primary display back to the user's original monitor if `device`
/// currently holds it.
pub(super) fn give_back(desktop: &Desktop, device: &str, desk: Option<&Desk>) {
    let Some(kde) = backend_is_kde(desktop) else {
        return;
    };
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if made.as_ref().is_some_and(|m| m.device == device) {
        back(&mut made, |name| apply_primary(kde, name));
        drop(made);
        if let Some(d) = desk {
            d.chose_primary(device, false);
        }
    }
}

/// Gives the primary display back to the user's original monitor on exit.
pub(super) fn give_back_any() {
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(kde) = made.as_ref().map(|m| m.kde) else {
        return;
    };
    back(&mut made, |name| apply_primary(kde, name));
}

fn backend_is_kde(desktop: &Desktop) -> Option<bool> {
    match desktop {
        Desktop::Gnome => Some(false),
        Desktop::Kde => Some(true),
        Desktop::Wlr(_) => None,
    }
}

fn current_primary(kde: bool) -> Option<String> {
    if kde {
        crate::kde::primary()
    } else {
        gnome::primary()
    }
}

fn apply_primary(kde: bool, connector: &str) -> bool {
    let res = if kde {
        crate::kde::set_primary(connector)
    } else {
        gnome::set_primary(connector)
    };
    match res {
        Ok(()) => true,
        Err(e) => {
            say!("could not make {connector} the main display: {e}");
            false
        }
    }
}

struct Taken {
    done: bool,
    from: Option<String>,
}

fn take(
    made: &mut Option<Made>,
    device: &str,
    display: &str,
    before: Option<String>,
    kde: bool,
    make: impl Fn(&str) -> bool,
) -> Taken {
    let from = made
        .as_ref()
        .map(|m| m.device.clone())
        .filter(|d| d != device);
    if made.as_ref().is_some_and(|m| m.display == display) {
        return Taken { done: true, from };
    }
    let Some(before) = before.filter(|b| b != display) else {
        return Taken {
            done: false,
            from: None,
        };
    };
    if !make(display) {
        return Taken {
            done: false,
            from: None,
        };
    }
    say!("{display}, device {device}'s monitor, is the main display");
    *made = Some(Made {
        device: device.to_owned(),
        display: display.to_owned(),
        before,
        kde,
    });
    Taken { done: true, from }
}

fn back(made: &mut Option<Made>, make: impl Fn(&str) -> bool) {
    if let Some(m) = made.take() {
        if make(&m.before) {
            say!("{} is the main display again", m.before);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn take_and_give_back_preserve_original_primary_across_devices() {
        let calls = RefCell::new(Vec::new());
        let make = |name: &str| {
            calls.borrow_mut().push(name.to_owned());
            true
        };
        let mut made = None;
        let t1 = take(
            &mut made,
            "phone",
            "Meta-0",
            Some("eDP-1".into()),
            false,
            make,
        );
        assert!(t1.done);
        assert_eq!(t1.from, None);
        // Second device takes primary; original primary stays eDP-1.
        let before = made.as_ref().map(|m| m.before.clone());
        let t2 = take(&mut made, "tablet", "Meta-1", before, false, make);
        assert!(t2.done);
        assert_eq!(t2.from.as_deref(), Some("phone"));
        back(&mut made, make);
        assert!(made.is_none());
        assert_eq!(*calls.borrow(), ["Meta-0", "Meta-1", "eDP-1"]);
    }
}
