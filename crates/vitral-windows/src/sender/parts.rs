// SPDX-License-Identifier: AGPL-3.0-only
//! The displays of a device's other screens (spec section 5.19): each part
//! of its link beyond the main one ([`vitral_sender::split`]) gets a display
//! of its own, added for it the first time and remembered by device and
//! place, put right of the display before it, the first right of the
//! device's main one.

use vitral_sender::split::Extra;
use vitral_sender::{ConnectedReceiver, Result};

use super::choose::{choose, Choice};
use super::running::Running;
use crate::capture::Shown;
use crate::extend;

/// Hands each of `parts` a display, right of `main`'s and of each other's;
/// `start` serves a display added, `used` names every display served.
pub(super) fn hand_out(
    parts: Vec<ConnectedReceiver>,
    main: &Running,
    extra: &mut Extra<Running>,
    used: &mut Vec<String>,
    start: impl Fn(&Shown) -> Result<Running>,
) {
    let mut left = edge(&main.shown, main.mode);
    for part in parts {
        let size = part.screen_size.map(vitral_sender::layout::landscape);
        let (device, place) = (part.device.clone(), part.place());
        let mut created = false;
        let made = extra.screen_for(&device, place, || {
            let names: Vec<&str> = used.iter().map(String::as_str).collect();
            let Some(Choice::Add(slot)) = choose(None, size, &[], &names) else {
                return Err("no more displays".into());
            };
            created = true;
            start(&extend::add_slot(slot)?)
        });
        let running = match made {
            Ok(running) => running,
            Err(e) => {
                say!(
                    "{}: no display for its screen {}: {e}",
                    part.name,
                    place + 1
                );
                continue;
            }
        };
        if !used.contains(&running.shown.model) {
            used.push(running.shown.model.clone());
        }
        running.take(part, size, true);
        beside(&mut running.shown, running.mode, left);
        if created {
            super::teardown::restore_when_ready(&device, place, &running.place);
        }
        left = edge(&running.shown, running.mode);
    }
}

/// The top right corner of a display showing `mode`.
fn edge(shown: &Shown, mode: (u32, u32)) -> (i32, i32) {
    (shown.x.saturating_add_unsigned(mode.0), shown.y)
}

/// Puts the display `shown`, in `mode`, with its top left corner at `at`;
/// Windows keeps it there for the next time.
fn beside(shown: &mut Shown, mode: (u32, u32), at: (i32, i32)) {
    if (shown.x, shown.y) == at {
        return;
    }
    #[cfg(windows)]
    {
        if !vitral_win32::display::attach(&shown.name, at.0, at.1, mode.0, mode.1) {
            say!(
                "Windows did not move {} beside the device's other",
                shown.model
            );
            return;
        }
    }
    let _ = mode;
    (shown.x, shown.y) = at;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_goes_right_of_the_one_before() {
        let mut shown = Shown {
            name: "\\\\.\\DISPLAY3".into(),
            model: "Vitral 2".into(),
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
            primary: false,
        };
        let main = Shown {
            x: 1920,
            y: 0,
            width: 1920,
            model: "Vitral 1".into(),
            ..shown.clone()
        };
        // The main display took the device's mode, wider than it started.
        let left = edge(&main, (2560, 1440));
        assert_eq!(left, (4480, 0));
        // Where it already is, nothing is asked of Windows.
        shown.x = 4480;
        beside(&mut shown, (1280, 800), left);
        assert_eq!((shown.x, shown.y), (4480, 0));
        assert_eq!(edge(&shown, (1280, 800)), (5760, 0));
    }
}
