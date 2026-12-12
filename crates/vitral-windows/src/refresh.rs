// SPDX-License-Identifier: AGPL-3.0-only
//! How many pictures a second each device's own display runs at. Windows
//! composes a display at its rate on the graphics card, whatever changes:
//! a display at 120 kept the driver's host (WUDFHost) at 28 % of a
//! computer's 3D engine, and windows dragged on the other monitors became
//! slow to convert. A display runs at [`STANDARD`] unless its device's
//! screen shows more pictures a second (`DisplayRate`) and the user chose
//! *Smooth* for it in the application (`smooth DEVICE on`): then at
//! [`SMOOTH`]. The driver offers both rates for every size
//! (`drivers/windows/modes.cpp`), so the rate is chosen with the mode.

use std::sync::Mutex;

/// The rate of a display, unless its device runs smooth.
pub const STANDARD: u32 = 60;
/// The rate of the display of a device that runs smooth.
pub const SMOOTH: u32 = 120;

/// The devices whose user chose *Smooth*, by fingerprint.
static CHOSEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The application chose, for `device`, *Smooth* (`on`) or not.
pub fn choose(device: &str, on: bool) {
    if let Ok(mut chosen) = CHOSEN.lock() {
        chosen.retain(|d| d != device);
        if on {
            chosen.push(device.to_owned());
        }
    }
}

/// True if the user chose *Smooth* for `device`.
pub fn chosen(device: &str) -> bool {
    CHOSEN
        .lock()
        .is_ok_and(|chosen| chosen.iter().any(|d| d == device))
}

/// The rate for the display of a device whose user chose `smooth` or not,
/// and whose screen shows `display` pictures a second, where it said.
pub fn wanted(smooth: bool, display: Option<u32>) -> u32 {
    if smooth && display.is_some_and(|hz| hz > STANDARD) {
        SMOOTH
    } else {
        STANDARD
    }
}

/// Of the rates a mode `offered`, the one to give for `wanted`: it, else
/// the highest below it (Windows may say 59 for 59.94), else the lowest
/// above; `None` where none is offered.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn nearest(offered: &[u32], wanted: u32) -> Option<u32> {
    let below = offered.iter().copied().filter(|&hz| hz <= wanted).max();
    below.or_else(|| offered.iter().copied().min())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_runs_at_60_unless_its_device_runs_smooth() {
        assert_eq!(wanted(false, None), 60);
        assert_eq!(wanted(false, Some(120)), 60);
        // Smooth chosen, but the device's screen shows 60, or did not say.
        assert_eq!(wanted(true, Some(60)), 60);
        assert_eq!(wanted(true, None), 60);
        assert_eq!(wanted(true, Some(90)), 120);
        assert_eq!(wanted(true, Some(144)), 120);
    }

    #[test]
    fn the_rate_given_is_the_nearest_offered_at_or_below() {
        assert_eq!(nearest(&[60, 120], 60), Some(60));
        assert_eq!(nearest(&[60, 120], 120), Some(120));
        assert_eq!(nearest(&[59, 119], 120), Some(119));
        assert_eq!(nearest(&[120], 60), Some(120));
        assert_eq!(nearest(&[], 60), None);
    }

    #[test]
    fn the_choice_is_kept_by_device() {
        choose("tablet-a", true);
        choose("phone-b", false);
        assert!(chosen("tablet-a"));
        assert!(!chosen("phone-b"));
        choose("tablet-a", false);
        assert!(!chosen("tablet-a"));
    }
}
