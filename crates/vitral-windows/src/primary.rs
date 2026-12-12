// SPDX-License-Identifier: AGPL-3.0-only
//! A device's own monitor as the main display (`primary DEVICE on|off`), as
//! the device asks for itself, and the main display given back: when the
//! device asks, when it leaves (its monitor no longer shown), when its
//! monitor is removed, and when the program ends. Windows picks a main
//! display of its own when the main one goes; giving it back first keeps
//! the one the user had.
//!
//! One device's monitor at a time: a second device that asks takes it, and
//! the main display it gives back is still the user's own.

use std::sync::{Mutex, Once};

/// The device whose monitor is the main display, that monitor, and the
/// user's own main display before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub device: String,
    pub display: String,
    pub before: String,
}

static MADE: Mutex<Option<Made>> = Mutex::new(None);

/// Makes `display`, the monitor of `device`, the main display (`on`), or
/// gives the main display back.
pub fn set(device: &str, on: bool, display: Option<String>) {
    match (on, display) {
        (false, _) => give_back(device),
        (true, None) => say!("device {device} has no monitor of its own to be the main display"),
        (true, Some(display)) => {
            let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
            let before = made.as_ref().map(|m| m.before.clone()).or_else(current);
            let taken = take(&mut made, device, &display, before, system::make_primary);
            drop(made);
            if let Some(from) = taken.from {
                told(&from, false);
            }
            told(device, taken.done);
            static AT_EXIT: Once = Once::new();
            // Also where the program ends keeping the monitors for later.
            AT_EXIT.call_once(|| vitral_sender::stdin::goodbye_at_exit(give_back_any));
        }
    }
}

/// Gives the main display back to the user's own, if `device`'s monitor
/// is it.
pub fn give_back(device: &str) {
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if made.as_ref().is_some_and(|m| m.device == device) {
        back(&mut made, system::make_primary);
        drop(made);
        told(device, false);
    }
}

fn give_back_any() {
    let device = MADE
        .lock()
        .ok()
        .and_then(|m| m.as_ref().map(|m| m.device.clone()));
    if let Some(device) = device {
        give_back(&device);
    }
}

/// What [`take`] did: whether the monitor is the main display now, and the
/// device whose monitor was before.
pub struct Taken {
    pub done: bool,
    pub from: Option<String>,
}

/// Makes `display` of `device` the main display with `make`, noting the
/// user's own main display `before`.
pub fn take(
    made: &mut Option<Made>,
    device: &str,
    display: &str,
    before: Option<String>,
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
            done: before_is(display),
            from: None,
        };
    };
    if !make(display) {
        say!("Windows did not make {display} the main display");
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
    });
    Taken { done: true, from }
}

/// Whether `display` is the main display already, as Windows says.
fn before_is(display: &str) -> bool {
    current().as_deref() == Some(display)
}

/// Gives the main display back to the user's own with `make`; where that
/// monitor is gone, Windows keeps the main display it chose.
pub fn back(made: &mut Option<Made>, make: impl Fn(&str) -> bool) {
    if let Some(m) = made.take() {
        if make(&m.before) {
            say!("{} is the main display again", m.before);
        } else {
            say!(
                "{} could not be the main display again; Windows chose one",
                m.before
            );
        }
    }
}

/// Tells the devices whether `device`'s monitor is the main display.
fn told(device: &str, primary: bool) {
    if let Some(desk) = crate::bring::desk() {
        desk.chose_primary(device, primary);
    }
}

/// The main display now.
fn current() -> Option<String> {
    system::primary()
}

#[cfg(windows)]
mod system {
    pub use vitral_win32::primary::{make_primary, primary};
}

#[cfg(not(windows))]
mod system {
    pub fn make_primary(_: &str) -> bool {
        false
    }
    pub fn primary() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn a_device_s_monitor_is_the_main_display_until_it_gives_it_back() {
        let calls = RefCell::new(Vec::new());
        let make = |d: &str| {
            calls.borrow_mut().push(d.to_owned());
            true
        };
        let mut made = None;
        let laptop = Some(r"\\.\DISPLAY1".to_owned());
        let t = take(&mut made, "tab", r"\\.\DISPLAY7", laptop.clone(), make);
        assert!(t.done && t.from.is_none());
        // Asked again: nothing to do.
        assert!(take(&mut made, "tab", r"\\.\DISPLAY7", laptop.clone(), make).done);
        // Another device takes it; the user's own is still the one to give back.
        let t = take(&mut made, "tv", r"\\.\DISPLAY8", laptop, make);
        assert_eq!(t.from.as_deref(), Some("tab"));
        assert_eq!(
            made.as_ref().map(|m| m.before.as_str()),
            Some(r"\\.\DISPLAY1")
        );
        back(&mut made, make);
        assert!(made.is_none());
        assert_eq!(
            *calls.borrow(),
            [r"\\.\DISPLAY7", r"\\.\DISPLAY8", r"\\.\DISPLAY1"]
        );
        // Windows refused: nothing noted, nothing to give back.
        let t = take(&mut made, "tab", r"\\.\DISPLAY7", Some("x".into()), |_| {
            false
        });
        assert!(!t.done && made.is_none());
    }
}
