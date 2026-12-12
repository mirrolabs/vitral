// SPDX-License-Identifier: AGPL-3.0-only
//! Which display a device that connects gets: the one it had last, whoever
//! connected first. Given by order of arrival, a tablet that came first took
//! the phone's display and the phone the tablet's, and both changed size,
//! which froze and blanked them for a moment. Else a free display already of
//! its size, else any free one, else a new one.

use std::collections::HashMap;

use vitral_sender::Result;
use vitral_win32::display_protocol::{display_name, MAX_DISPLAYS};

use super::Running;
use crate::capture::Shown;
use crate::extend;

/// A display no device holds: the one made at the start, or that of a
/// device that left (`key`, its device).
pub(super) struct Free<'a> {
    pub key: Option<&'a str>,
    pub name: &'a str,
    pub mode: (u32, u32),
}

/// What a device gets.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Choice<'a> {
    /// A free display: the one made at the start (`None`) or a device's.
    Free(Option<&'a str>),
    /// A display to add, by its slot.
    Add(u8),
}

/// The display for a device that had `preferred` last and whose screen is
/// `size` pixels, among `free` displays, with `used` (the names of every
/// display a screen serves, free or not) not to be added again. `None` when
/// every display is used.
pub(super) fn choose<'a>(
    preferred: Option<&str>,
    size: Option<(u32, u32)>,
    free: &[Free<'a>],
    used: &[&str],
) -> Option<Choice<'a>> {
    let pick = |f: &Free<'a>| Choice::Free(f.key);
    if let Some(name) = preferred {
        if let Some(f) = free.iter().find(|f| f.name == name) {
            return Some(pick(f));
        }
        if let Some(slot) = slot_of(name).filter(|_| !used.contains(&name)) {
            return Some(Choice::Add(slot));
        }
    }
    let wide = size.map(|(w, h)| (w.max(h), w.min(h)));
    if let Some(f) = free.iter().find(|f| Some(f.mode) == wide) {
        return Some(pick(f));
    }
    if let Some(f) = free.first() {
        return Some(pick(f));
    }
    (0..MAX_DISPLAYS)
        .find(|&slot| !used.contains(&display_name(slot).as_str()))
        .map(Choice::Add)
}

/// The slot of display `name` ("Vitral 2" is slot 1).
fn slot_of(name: &str) -> Option<u8> {
    (0..MAX_DISPLAYS).find(|&slot| display_name(slot) == name)
}

/// Picks the display for `device`, whose screen is `size` pixels, when it
/// connects without one ([`choose`]). In order of preference:
///
/// 1. the display it had last, even if another device connected first;
/// 2. a free display of its size;
/// 3. any free display: the one made at start, or one a device left. A
///    device whose identity changed reuses one rather than adding another;
/// 4. a new display, which `start` serves.
pub(super) fn screen_for(
    device: &str,
    size: Option<(u32, u32)>,
    spare: &mut Option<Running>,
    added: &mut HashMap<String, Running>,
    start: impl FnOnce(&Shown) -> Result<Running>,
) -> Result<Running> {
    let preferred = crate::remembered::display_of(device);
    let names: Vec<&str> = spare
        .iter()
        .chain(added.values())
        .map(|r| r.shown.model.as_str())
        .collect();
    let starting = spare.iter().map(|r| (None, r));
    let left = added
        .iter()
        .filter(|(_, r)| r.unused())
        .map(|(key, r)| (Some(key.as_str()), r));
    let free: Vec<Free<'_>> = starting
        .chain(left)
        .map(|(key, r)| Free {
            key,
            name: &r.shown.model,
            mode: r.mode,
        })
        .collect();
    let choice = match choose(preferred.as_deref(), size, &free, &names) {
        Some(Choice::Free(key)) => Ok(key.map(str::to_owned)),
        Some(Choice::Add(slot)) => Err(slot),
        None => return Err("no more displays: every device has one already".into()),
    };
    match choice {
        Ok(None) => spare.take().ok_or_else(|| "no display free".into()),
        Ok(Some(key)) => {
            say!("device {key} left; its monitor goes to device {device}");
            added.remove(&key).ok_or_else(|| "no display free".into())
        }
        Err(slot) => start(&extend::add_slot(slot)?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: (u32, u32) = (2340, 1080);
    const TABLET: (u32, u32) = (2560, 1600);

    #[test]
    fn a_device_gets_the_display_it_had_whoever_came_first() {
        // At the start only Vitral 1 is made, of the phone's size, the
        // phone's; the tablet, which had Vitral 2, comes first.
        let start = [Free {
            key: None,
            name: "Vitral 1",
            mode: PHONE,
        }];
        let used = ["Vitral 1"];
        assert_eq!(
            choose(Some("Vitral 2"), Some(TABLET), &start, &used),
            Some(Choice::Add(1))
        );
        // The phone then gets Vitral 1, made at the start.
        assert_eq!(
            choose(
                Some("Vitral 1"),
                Some(PHONE),
                &start,
                &["Vitral 1", "Vitral 2"]
            ),
            Some(Choice::Free(None))
        );
    }

    #[test]
    fn a_new_device_gets_a_free_display_of_its_size_first() {
        let free = [
            Free {
                key: Some("phone"),
                name: "Vitral 1",
                mode: PHONE,
            },
            Free {
                key: Some("tablet"),
                name: "Vitral 2",
                mode: TABLET,
            },
        ];
        let used = ["Vitral 1", "Vitral 2"];
        // Held upright: the same screen.
        assert_eq!(
            choose(None, Some((1600, 2560)), &free, &used),
            Some(Choice::Free(Some("tablet")))
        );
        // No size of its own among them: the first free one.
        assert_eq!(
            choose(None, Some((1920, 1080)), &free, &used),
            Some(Choice::Free(Some("phone")))
        );
    }

    #[test]
    fn with_no_display_free_one_is_added_in_the_first_slot_left() {
        assert_eq!(
            choose(None, Some(PHONE), &[], &["Vitral 1", "Vitral 3"]),
            Some(Choice::Add(1))
        );
        // Its own display is another device's now: the first slot left.
        assert_eq!(
            choose(Some("Vitral 1"), None, &[], &["Vitral 1"]),
            Some(Choice::Add(1))
        );
        let all: Vec<String> = (0..MAX_DISPLAYS).map(display_name).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        assert_eq!(choose(None, None, &[], &all), None);
    }
}
