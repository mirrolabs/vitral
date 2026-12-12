// SPDX-License-Identifier: AGPL-3.0-only
//! Extending the desktop: displays that do not exist, which receivers then
//! show, so that windows can be moved onto them. Windows lets only a display
//! driver make them (its indirect display model, IddCx): Vitral's own
//! (`drivers/windows`; `docs/windows.md`, The display driver), asked through
//! its device interface (`vitral_win32::display_driver`).
//!
//! Each device gets a display of its own, by slot, with the same identifier
//! every time, so that Windows keeps where it goes and its mode: slot 0 is
//! made at the start, and a device gets the display it had last whoever
//! connects first ([`crate::remembered`]). A display stays while sharing runs
//! so brief disconnects do not rearrange windows, and is removed when sharing
//! stops or the application quits.

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use vitral_sender::Result;
#[cfg(windows)]
use vitral_win32::display_protocol::{display_id, Mode};
use vitral_win32::display_protocol::{display_name, MAX_DISPLAYS};

use crate::capture::{self, Shown};

mod looks;
use looks::Backoff;

/// How long a new display may take to appear.
const APPEARS_WITHIN: Duration = Duration::from_secs(15);
/// How long Windows may take to settle a new monitor's place.
const SETTLES_WITHIN: Duration = Duration::from_secs(5);
/// After this long without the new display on the desktop, Windows is asked
/// to extend the desktop: it may have made the display mirror another.
const MIRRORED_AFTER: Duration = Duration::from_secs(6);
/// After this long without the new display, the driver's displays Windows
/// keeps disconnected are put on the desktop: Windows remembers a display it
/// once saw disconnected, and makes it so again.
const ATTACH_AFTER: Duration = Duration::from_secs(2);
/// The size a new display starts with, until a device says its own (then
/// remembered); it starts at [`crate::refresh::STANDARD`] pictures a second.
#[cfg_attr(not(windows), allow(dead_code))]
const START: (u32, u32) = (1920, 1080);

#[cfg(windows)]
fn driver() -> io::Result<vitral_win32::display_driver::Driver> {
    vitral_win32::display_driver::Driver::open()
}

#[cfg(not(windows))]
fn driver() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Vitral's display driver is for Windows",
    ))
}

/// True if the driver is installed and working.
pub fn available() -> bool {
    driver().is_ok()
}

/// True if `monitor` is the display of `slot`, by the name its EDID gives.
fn of_slot(monitor: &Shown, slot: u8) -> bool {
    monitor
        .model
        .trim()
        .eq_ignore_ascii_case(&display_name(slot))
}

/// The first device's display once Windows shows it: the one there already
/// if there is one (left by an earlier run), else a new one. The displays
/// are removed when the program ends with its input, or by [`remove`].
pub fn add(before: &[Shown]) -> Result<Shown> {
    say!("monitors before extending: {}", described(before));
    vitral_sender::stdin::undo_at_exit(remove);
    add_slot(0)
}

/// The display of `slot`, added if it is not there, once Windows shows it:
/// another device's ([`crate::sender`] chooses the slot). The others stay
/// as they are.
pub fn add_slot(slot: u8) -> Result<Shown> {
    let existed = ask(slot).map_err(|e| {
        format!(
            "extending needs Vitral's display driver, which did not answer ({e}); \
             see docs/windows.md, The display driver"
        )
    })?;
    let name = display_name(slot);
    let started = Instant::now();
    let (mut extended, mut attached) = (false, false);
    let (mut now, mut backoff) = (Vec::new(), Backoff::default());
    while started.elapsed() < APPEARS_WITHIN {
        now = capture::monitors()?.into_iter().map(|(_, m)| m).collect();
        if let Some(found) = now.iter().find(|m| of_slot(m, slot)) {
            let found = settled(found.clone());
            let how = if existed {
                "is there already"
            } else {
                "is new"
            };
            say!(
                "the display {name} {how} (after {} ms): {}",
                started.elapsed().as_millis(),
                described(std::slice::from_ref(&found))
            );
            return Ok(found);
        }
        if !attached && started.elapsed() > ATTACH_AFTER {
            attached = true;
            attach_disconnected(&now);
        }
        if !extended && started.elapsed() > MIRRORED_AFTER {
            extended = true;
            extend_desktop();
        }
        thread::sleep(backoff.next());
    }
    Err(format!(
        "the display {name} did not appear; the monitors now: {}",
        described(&now)
    )
    .into())
}

/// Asks the driver for the display of `slot`; true if it was there already.
#[cfg(windows)]
fn ask(slot: u8) -> io::Result<bool> {
    let driver = driver()?;
    if slot == 0 {
        // Before the first display, so that no display is drawn anew.
        if let Some(card) = render_card() {
            driver.render_adapter(card)?;
        }
    }
    // The size its device had last, so that it need not change when the
    // device connects again.
    let (width, height) = crate::remembered::size_of(&display_name(slot)).unwrap_or(START);
    let mode = Mode {
        width,
        height,
        refresh: crate::refresh::STANDARD,
    };
    Ok(driver
        .add(&display_id(slot), mode, &display_name(slot))?
        .existed)
}

/// The card that draws the displays: the one the screen capture records
/// them on, so that no picture crosses from one card to another on its way
/// to the capture (`vitral_win32::render_card`); said once in the log, with
/// the card that codes the video. `None` where the system lists no card:
/// the driver then leaves the choice to the system.
#[cfg(windows)]
fn render_card() -> Option<(u32, i32)> {
    use vitral_win32::{adapter, nv12, render_card, video};
    let mut cards = adapter::cards();
    for card in &mut cards {
        card.encoders = video::encoders_of(card.luid);
    }
    let only = std::env::var("VITRAL_VIDEO_ENCODER")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let Some(choice) = render_card::choose(&cards, |name| nv12::wanted(name, only.as_deref()))
    else {
        say!(
            "graphics cards: none listed; Windows chooses the one that draws the virtual displays"
        );
        return None;
    };
    say!("{}", render_card::described(&cards, &choice));
    cards.get(choice.render).map(|card| card.luid)
}

#[cfg(not(windows))]
fn ask(_slot: u8) -> io::Result<bool> {
    driver().map(|()| false)
}

/// How near a mode's shape must be to a device's screen to suit it.
#[cfg_attr(not(windows), allow(dead_code))]
const SAME_SHAPE: f64 = 0.03;

/// The mode among `offered` that suits a device whose screen is `device`
/// pixels, held either way: of its shape, the largest no larger than it, or
/// the smallest larger one; `None` if no mode has its shape. The driver's
/// modes are wide, so a device held upright gets a wide mode of its shape.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn suited_mode(offered: &[(u32, u32)], device: (u32, u32)) -> Option<(u32, u32)> {
    let wide = (device.0.max(device.1), device.0.min(device.1));
    if wide.1 == 0 {
        return None;
    }
    let shape = f64::from(wide.0) / f64::from(wide.1);
    let alike: Vec<(u32, u32)> = offered
        .iter()
        .copied()
        .filter(|&(w, h)| w >= h && h > 0)
        .filter(|&(w, h)| (f64::from(w) / f64::from(h) / shape - 1.0).abs() <= SAME_SHAPE)
        .collect();
    let area = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
    let within = alike.iter().filter(|&&(w, h)| w <= wide.0 && h <= wide.1);
    within
        .max_by_key(|&&m| area(m))
        .or_else(|| alike.iter().min_by_key(|&&m| area(m)))
        .copied()
}

/// Gives the virtual monitor `name`, now `current`, the mode that suits a
/// device whose screen is `device` pixels, so that the device shows the
/// desktop at its own resolution, at `hz` pictures a second
/// ([`crate::refresh`]); the mode it then has, which the display `model`
/// ("Vitral 1") starts with the next time ([`crate::remembered`]).
pub fn suit(
    name: &str,
    model: &str,
    current: (u32, u32),
    device: (u32, u32),
    hz: u32,
) -> (u32, u32) {
    #[cfg(windows)]
    {
        use vitral_win32::display;
        let offered = display::modes(name);
        let mode = suited_mode(&offered, device).unwrap_or_else(|| {
            say!(
                "{model}: no mode of the shape of the device's screen \
                 ({}x{}) among the {} offered; it stays {}x{}",
                device.0,
                device.1,
                offered.len(),
                current.0,
                current.1
            );
            current
        });
        let rate = crate::refresh::nearest(&display::rates(name, mode.0, mode.1), hz);
        let now = display::current(name).map(|(_, _, hz)| hz);
        if mode == current && (rate.is_none() || rate == now) {
            crate::remembered::remember(model, mode);
            return current;
        }
        let at = rate.map_or(String::new(), |hz| format!(" at {hz} Hz"));
        if display::set_mode(name, mode.0, mode.1, rate) {
            say!(
                "{model} is set to {}x{}{at}, for the device's screen of {}x{}",
                mode.0,
                mode.1,
                device.0,
                device.1
            );
            crate::remembered::remember(model, mode);
            return mode;
        }
        say!(
            "Windows refused the mode {}x{}{at} for {model}",
            mode.0,
            mode.1
        );
    }
    let _ = (name, model, device, hz);
    current
}

/// Gives the virtual monitor `name`, the display `model`, shown on
/// `device`, the scale chosen for it: `choice` when the application chose
/// one now (`Some(None)` for its kind of device again), else the one chosen
/// before, else the one for its kind of device
/// ([`vitral_sender::command::default_scale`]).
pub fn rescale(name: &str, model: &str, device: &str, choice: Option<Option<u32>>) {
    if let Some(choice) = choice {
        crate::remembered::remember_scale(model, choice);
    }
    let Some(percent) = crate::remembered::scale_of(model)
        .or_else(|| vitral_sender::command::default_scale(device))
    else {
        return;
    };
    #[cfg(windows)]
    {
        use vitral_win32::scale;
        if scale::scale(name) == Some(percent) {
            return;
        }
        if scale::set_scale(name, percent) {
            say!("{model} is scaled to {percent} %");
        } else {
            say!("Windows did not scale {model} to {percent} %");
        }
    }
    let _ = (name, percent);
}

/// `monitor` once Windows has stopped moving it: at the same place for
/// [`looks::STILL_FOR`], within a few seconds ([`crate::place`] follows it
/// afterwards).
fn settled(monitor: Shown) -> Shown {
    let started = Instant::now();
    let name = monitor.name.clone();
    let look = || {
        let now = capture::monitors().ok()?;
        now.into_iter().map(|(_, m)| m).find(|m| m.name == name)
    };
    looks::settle(monitor, SETTLES_WITHIN, look, thread::sleep, || {
        started.elapsed()
    })
}

/// The monitors, for messages: name, size and place.
fn described(monitors: &[Shown]) -> String {
    monitors
        .iter()
        .map(|m| {
            format!(
                "{} ({}) {}x{} at {},{}",
                m.name, m.model, m.width, m.height, m.x, m.y
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The driver slot matching a virtual monitor's EDID model name (e.g. "Vitral 2" -> slot 1).
pub fn slot_of_model(model: &str) -> Option<u8> {
    let trimmed = model.trim();
    (0..MAX_DISPLAYS).find(|&slot| trimmed.eq_ignore_ascii_case(&display_name(slot)))
}

/// Removes one virtual display slot through the driver.
pub fn remove_slot(slot: u8) {
    #[cfg(windows)]
    if let Err(e) = driver().and_then(|driver| driver.remove(&display_id(slot))) {
        say!("{} could not be removed ({e})", display_name(slot));
    }
    #[cfg(not(windows))]
    let _ = slot;
}

/// Removes the virtual display identified by `model`, if it is one of Vitral's slots.
pub fn remove_model(model: &str) -> bool {
    let Some(slot) = slot_of_model(model) else {
        return false;
    };
    remove_slot(slot);
    true
}

/// Removes the driver's displays.
pub fn remove() {
    #[cfg(windows)]
    if let Err(e) = driver().and_then(|driver| driver.remove_all()) {
        say!("the displays could not be removed ({e})");
    }
}

/// Waits up to `within` for the driver to answer, as it starts once
/// installed; true if it answered.
pub fn settle(within: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < within {
        if available() {
            return true;
        }
        thread::sleep(looks::LOOK_EVERY);
    }
    false
}

#[cfg(windows)]
fn extend_desktop() {
    if !vitral_win32::display::extend_desktop() {
        say!("Windows did not extend the desktop");
    }
}

#[cfg(not(windows))]
fn extend_desktop() {}

/// Puts the driver's monitors that Windows keeps disconnected on the
/// desktop, one after another right of the monitors `now`, so that they
/// extend it.
#[cfg(windows)]
fn attach_disconnected(now: &[Shown]) {
    use vitral_win32::display;
    let mut x = now.iter().map(|m| m.x + m.width as i32).max().unwrap_or(0);
    for device in display::detached(vitral_win32::display_protocol::ADAPTER_NAME) {
        // Full HD if offered: the device's own mode follows once it shows.
        let modes = display::modes(&device);
        let (width, height) = if modes.contains(&(1920, 1080)) {
            (1920, 1080)
        } else {
            modes.first().copied().unwrap_or((1920, 1080))
        };
        if display::attach(&device, x, 0, width, height) {
            say!("{device} was disconnected; it now extends the desktop");
            x += width as i32;
        } else {
            say!("{device} is disconnected and Windows did not connect it");
        }
    }
}

#[cfg(not(windows))]
fn attach_disconnected(_now: &[Shown]) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(name: &str, model: &str) -> Shown {
        Shown {
            name: name.into(),
            model: model.into(),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            primary: false,
        }
    }

    #[test]
    fn a_display_is_told_by_its_name() {
        assert!(of_slot(&shown(r"\\.\DISPLAY5", "Vitral 1"), 0));
        assert!(!of_slot(&shown(r"\\.\DISPLAY5", "Vitral 1"), 1));
        assert!(of_slot(&shown(r"\\.\DISPLAY6", " vitral 8 "), 7));
        assert!(!of_slot(&shown(r"\\.\DISPLAY1", "DELL U2720Q"), 0));
        assert!(!of_slot(&shown(r"\\.\DISPLAY2", ""), 0));
        assert_eq!(slot_of_model("Vitral 1"), Some(0));
        assert_eq!(slot_of_model(" vitral 2 "), Some(1));
        assert_eq!(slot_of_model("DELL U2720Q"), None);
    }

    #[test]
    fn a_device_gets_a_mode_of_its_shape() {
        let offered = [
            (1920, 1080),
            (1920, 1200),
            (2048, 1536),
            (2400, 1080),
            (2560, 1600),
        ];
        // A tablet of 2560 by 1600, held either way.
        assert_eq!(suited_mode(&offered, (2560, 1600)), Some((2560, 1600)));
        assert_eq!(suited_mode(&offered, (1600, 2560)), Some((2560, 1600)));
        // Its picture brought down by the page: the largest that fits.
        assert_eq!(suited_mode(&offered, (2400, 1500)), Some((1920, 1200)));
        // A phone, and an iPad.
        assert_eq!(suited_mode(&offered, (1080, 2400)), Some((2400, 1080)));
        assert_eq!(suited_mode(&offered, (2732, 2048)), Some((2048, 1536)));
        // Smaller than every mode of its shape: the smallest of them.
        assert_eq!(suited_mode(&offered, (1280, 800)), Some((1920, 1200)));
        // No mode of its shape.
        assert_eq!(suited_mode(&offered, (1000, 1000)), None);
        assert_eq!(suited_mode(&offered, (0, 0)), None);
    }

    #[test]
    fn without_the_driver_extending_says_so() {
        // No driver here.
        assert!(!available());
    }
}
