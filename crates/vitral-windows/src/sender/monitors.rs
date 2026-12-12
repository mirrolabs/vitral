// SPDX-License-Identifier: AGPL-3.0-only
//! The monitors of this computer: listed (`--list-monitors`), for the user
//! and Vitral's application, and found again by what names them there.

use std::collections::HashMap;

use vitral_sender::command::{monitor_line, Monitor};
use vitral_sender::Result;

use super::running::Running;
use crate::capture::{self, Shown};

/// Writes the monitors, one a line ([`monitor_line`]).
pub(super) fn list(monitors: &[Shown]) {
    for (number, shown) in monitors.iter().enumerate() {
        println!("{}", monitor_line(number, &listed(number, shown)));
    }
}

/// What names monitor `number`, `shown`, in commands: its name, as
/// `\\.\DISPLAY2`, or its number where it has none in one word.
pub(super) fn id(number: usize, shown: &Shown) -> String {
    let name = shown.name.trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        number.to_string()
    } else {
        name.to_owned()
    }
}

fn listed(number: usize, shown: &Shown) -> Monitor {
    Monitor {
        id: id(number, shown),
        width: shown.width,
        height: shown.height,
        x: shown.x,
        y: shown.y,
        primary: shown.primary,
        model: shown.model.clone(),
    }
}

/// The monitor `id` names among `monitors` ([`id`]): by its name, or by its
/// number.
pub(super) fn find(monitors: &[Shown], id: &str) -> Option<Shown> {
    let numbered = || id.parse::<usize>().ok().and_then(|n| monitors.get(n));
    monitors
        .iter()
        .enumerate()
        .find(|(number, shown)| self::id(*number, shown) == id)
        .map(|(_, shown)| shown)
        .or_else(numbered)
        .cloned()
}

/// What tells the screen of monitor `shown` from others: its name and
/// where it is.
pub(super) fn key(shown: &Shown) -> String {
    format!("{} {},{}", shown.name, shown.x, shown.y)
}

/// The monitors of this computer, the primary first.
pub(super) fn all() -> Result<Vec<Shown>> {
    Ok(capture::monitors()?.into_iter().map(|(_, m)| m).collect())
}

/// The primary monitor, for devices that mirror it.
pub(super) fn primary() -> Result<Shown> {
    all()?.into_iter().next().ok_or_else(|| "no monitor".into())
}

/// The monitor for a device that mirrors `chosen`, else the one shown
/// when none is chosen, `default`, or the primary one; the log says when
/// the one chosen is gone.
pub(super) fn mirrored(
    program: &str,
    chosen: Option<&str>,
    default: Option<&Shown>,
) -> Result<Shown> {
    if let Some(id) = chosen {
        match all().map(|monitors| find(&monitors, id)) {
            Ok(Some(shown)) => return Ok(shown),
            Ok(None) => eprintln!("{program}: there is no monitor {id}; the main one is shown"),
            Err(e) => eprintln!("{program}: the monitors cannot be listed ({e})"),
        }
    }
    match default {
        Some(shown) => Ok(shown.clone()),
        None => primary(),
    }
}

/// What the log calls `shown`: its name, and whether it is primary.
pub(super) fn describe(shown: &Shown) -> String {
    let name = if shown.name.is_empty() {
        "a monitor"
    } else {
        &shown.name
    };
    if shown.primary {
        format!("{name} (primary)")
    } else {
        name.to_string()
    }
}

/// The screen of the monitor `shown` that devices mirror: the one serving
/// it, or one `start` starts.
pub(super) fn mirror_screen<'a>(
    mirrors: &'a mut HashMap<String, Running>,
    shown: &Shown,
    start: impl FnOnce(&Shown) -> Result<Running>,
) -> Result<&'a mut Running> {
    let key = key(shown);
    if !mirrors.contains_key(&key) {
        say!("showing {} to the devices that mirror it", describe(shown));
        mirrors.insert(key.clone(), start(shown)?);
    }
    mirrors.get_mut(&key).ok_or_else(|| "no screen".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(name: &str, primary: bool) -> Shown {
        Shown {
            name: name.into(),
            model: "DELL U2720Q".into(),
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
            primary,
        }
    }

    #[test]
    fn a_monitor_is_found_by_its_name_or_its_number() {
        let monitors = [shown(r"\\.\DISPLAY2", true), shown("", false)];
        assert_eq!(id(0, &monitors[0]), r"\\.\DISPLAY2");
        assert_eq!(id(1, &monitors[1]), "1");
        assert_eq!(find(&monitors, r"\\.\DISPLAY2"), Some(monitors[0].clone()));
        assert_eq!(find(&monitors, "1"), Some(monitors[1].clone()));
        assert_eq!(find(&monitors, "0"), Some(monitors[0].clone()));
        assert_eq!(find(&monitors, r"\\.\DISPLAY9"), None);
        assert_eq!(
            monitor_line(0, &listed(0, &monitors[0])),
            r"0: \\.\DISPLAY2 (primary) 2560x1440 at 0,0 · DELL U2720Q"
        );
    }
}
