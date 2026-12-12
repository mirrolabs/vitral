// SPDX-License-Identifier: AGPL-3.0-only
//! The size each display had last, so that it starts with it the next time:
//! a display that changes size when its device connects blanks for a couple
//! of seconds, and its device shows the last picture meanwhile. And the
//! display each device had last, so that it gets the same one whichever
//! device connects first: given another's, both changed size. Kept in a
//! file of the user's (`%LOCALAPPDATA%\Vitral\displays.txt`), one line a
//! display, `Vitral 1=2340x1080`, and one a device, `device 03d8-074a=Vitral
//! 1`. Only sizes the driver offers ([`SIZES`]) are taken from it.

// Displays are made on Windows only; the rest is tested everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::fs;
use std::path::PathBuf;

use vitral_win32::display_protocol::SIZES;

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Vitral").join("displays.txt"))
}

/// The size display `name` had last, if one the driver offers.
pub fn size_of(name: &str) -> Option<(u32, u32)> {
    let text = fs::read_to_string(file()?).ok()?;
    read(&text, name)
}

/// Remembers that display `name` has `size`.
pub fn remember(name: &str, size: (u32, u32)) {
    store(name, &format!("{}x{}", size.0, size.1));
}

/// The scale, in percent, chosen in the application for display `name`;
/// `None` where none was, or "auto" was chosen.
pub fn scale_of(name: &str) -> Option<u32> {
    let text = fs::read_to_string(file()?).ok()?;
    let percent = value(&text, &scale_key(name))?.parse().ok()?;
    vitral_win32::scale_steps::SCALES
        .contains(&percent)
        .then_some(percent)
}

/// Remembers the scale chosen for display `name`; `None` for "auto".
pub fn remember_scale(name: &str, percent: Option<u32>) {
    let value = percent.map_or_else(|| "auto".to_owned(), |p| p.to_string());
    store(&scale_key(name), &value);
}

fn scale_key(name: &str) -> String {
    format!("scale {name}")
}

/// The display `device` had last, such as "Vitral 2".
pub fn display_of(device: &str) -> Option<String> {
    let text = fs::read_to_string(file()?).ok()?;
    value(&text, &device_key(device)).map(str::to_owned)
}

/// Remembers that `device` has display `name`.
pub fn assign(device: &str, name: &str) {
    store(&device_key(device), name);
}

fn device_key(device: &str) -> String {
    format!("device {device}")
}

/// Writes `key=value` to the file, unless it says so already.
fn store(key: &str, value_now: &str) {
    let Some(path) = file() else {
        return;
    };
    let before = fs::read_to_string(&path).unwrap_or_default();
    if value(&before, key) == Some(value_now) {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(&path, with(&before, key, value_now));
}

/// The value `text` gives `key`.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
}

/// The size `text` gives `name`, if the driver offers it.
fn read(text: &str, name: &str) -> Option<(u32, u32)> {
    let (width, height) = value(text, name)?.split_once('x')?;
    let size = (width.parse().ok()?, height.parse().ok()?);
    SIZES.contains(&size).then_some(size)
}

/// `text` with `key` given `value`, other lines kept.
fn with(text: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| line.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(str::to_owned)
        .collect();
    lines.push(format!("{key}={value}"));
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_read_back_for_its_display() {
        let text = with("", "Vitral 1", "2340x1080");
        let text = with(&text, "Vitral 2", "2560x1600");
        let text = with(&text, "Vitral 1", "2400x1080");
        assert_eq!(read(&text, "Vitral 1"), Some((2400, 1080)));
        assert_eq!(read(&text, "Vitral 2"), Some((2560, 1600)));
        assert_eq!(read(&text, "Vitral 3"), None);
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn a_device_keeps_its_display() {
        let text = with("Vitral 1=2340x1080\n", &device_key("03d8"), "Vitral 2");
        let text = with(&text, &device_key("5077"), "Vitral 1");
        assert_eq!(value(&text, &device_key("03d8")), Some("Vitral 2"));
        assert_eq!(value(&text, &device_key("5077")), Some("Vitral 1"));
        assert_eq!(read(&text, "Vitral 1"), Some((2340, 1080)));
        assert_eq!(value(&text, &device_key("other")), None);
    }

    #[test]
    fn a_size_the_driver_does_not_offer_is_not_taken() {
        assert_eq!(read("Vitral 1=1234x567\n", "Vitral 1"), None);
        assert_eq!(read("Vitral 1=nonsense\n", "Vitral 1"), None);
    }
}
