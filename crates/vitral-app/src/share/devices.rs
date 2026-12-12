// SPDX-License-Identifier: AGPL-3.0-only
//! The devices that show the desktop, as the program says they come and
//! go; and how each shows it: with a monitor of its own, or mirroring one
//! that exists, as chosen for it and remembered ([`crate::remember`]).

use std::time::Instant;

use super::Sharing;
use crate::events::Arrival;
use crate::remember::{self, DeviceChoice};

/// A device that connected: its name, fingerprint (its name to the sender),
/// whether it mirrors a monitor that exists and which (`None` for the
/// sender's choice), its monitor's scale (`None` for its kind) and the size
/// it shows the cursor at, both in percent; whether it is linked by a USB
/// cable; whether its link takes the computer's sound, and whether the
/// computer's user lets it play it.
pub struct Device {
    pub name: String,
    pub id: Option<String>,
    pub connected: bool,
    pub mirror: bool,
    pub monitor: Option<String>,
    pub scale: Option<u32>,
    pub cursor: u32,
    pub usb: bool,
    pub takes_sound: bool,
    pub sound_on: bool,
    /// Whether its own monitor runs smooth (120 Hz).
    pub smooth: bool,
    /// True while the user explicitly turned this screen off from the app.
    pub disabled: bool,
}

impl Device {
    /// What is remembered of it.
    pub(super) fn choice(&self) -> DeviceChoice {
        DeviceChoice {
            mirror: self.mirror,
            monitor: self.monitor.clone(),
            sound: self.sound_on,
            smooth: self.smooth,
        }
    }
}

impl Sharing {
    /// Tells the sender, as it starts, what was chosen for each device, so
    /// that each shows the desktop as chosen from its first connection.
    pub(super) fn recall_devices(&mut self) {
        for command in recalled_commands(&remember::devices()) {
            let _ = self.runner.command(&command);
        }
    }

    /// A device connected, as `arrival` says.
    pub(super) fn connected(&mut self, arrival: Arrival) {
        let Arrival {
            name,
            id,
            usb,
            sound,
        } = arrival;
        self.asking = false;
        // A device that comes back clears what went wrong with it.
        if self
            .problem
            .as_ref()
            .is_some_and(|(_, t)| t.contains(&name))
        {
            self.problem = None;
        }
        match self.devices.iter_mut().find(|d| d.name == name) {
            Some(device) => {
                device.connected = true;
                device.disabled = false;
                device.id = id.or(device.id.take());
                device.usb = usb;
                device.takes_sound = sound;
            }
            None => {
                let cursor = id
                    .as_deref()
                    .and_then(remembered_cursor)
                    .unwrap_or_else(|| default_cursor(&name));
                let choice = id.as_deref().map(remember::device).unwrap_or_default();
                self.devices.push(Device {
                    name: name.clone(),
                    id,
                    connected: true,
                    mirror: choice.mirror,
                    monitor: choice.monitor,
                    scale: None,
                    cursor,
                    usb,
                    takes_sound: sound,
                    sound_on: choice.sound,
                    smooth: choice.smooth,
                    disabled: false,
                });
            }
        }
        // The cursor's size chosen for it, or the one for its kind of device,
        // which the sender does not keep.
        if let Some(device) = self
            .devices
            .iter()
            .find(|d| d.name == name && d.cursor != 100)
        {
            if let Some(id) = device.id.clone() {
                let _ = self.runner.command(&cursor_command(&id, device.cursor));
            }
        }
    }

    /// Device `name` left.
    pub(super) fn left(&mut self, name: &str) {
        if let Some(device) = self.devices.iter_mut().find(|d| d.name == name) {
            device.connected = false;
        }
    }

    /// The program ended: no device shows the desktop any longer.
    pub(super) fn end(&mut self) {
        self.ended = Some(Instant::now());
        for device in &mut self.devices {
            device.connected = false;
        }
    }

    /// Has device `index` mirror a monitor that exists, `monitor` (`None`
    /// for the sender's choice), or extend the desktop with a monitor of
    /// its own: the sender lets it go, and it connects again to the other.
    /// The choice is remembered for the device.
    pub fn set_shows(&mut self, index: usize, mirror: bool, monitor: Option<String>) {
        let Some(device) = self.devices.get_mut(index) else {
            return;
        };
        let Some(id) = device.id.as_deref() else {
            return;
        };
        let monitor = monitor.filter(|_| mirror);
        if (device.mirror, &device.monitor) == (mirror, &monitor) {
            return;
        }
        if self
            .runner
            .command(&mode_command(id, mirror, monitor.as_deref()))
            .is_ok()
        {
            (device.mirror, device.monitor) = (mirror, monitor);
            remember::save_device(id, Some(&device.choice()));
        }
    }
}

impl Sharing {
    /// Gives device `index`'s monitor the scale `percent`, or the one for
    /// its kind of device (`None`).
    pub fn set_scale(&mut self, index: usize, percent: Option<u32>) {
        let Some(device) = self.devices.get_mut(index) else {
            return;
        };
        let Some(id) = device.id.as_deref() else {
            return;
        };
        if device.scale != percent && self.runner.command(&scale_command(id, percent)).is_ok() {
            device.scale = percent;
        }
    }
}

impl Sharing {
    /// Has device `index`'s own monitor run smooth (120 Hz, where its
    /// screen shows as many) or at 60 Hz, and remembers it for the device.
    pub fn set_smooth(&mut self, index: usize, on: bool) {
        let Some(device) = self.devices.get_mut(index) else {
            return;
        };
        let Some(id) = device.id.as_deref() else {
            return;
        };
        if device.smooth != on && self.runner.command(&smooth_command(id, on)).is_ok() {
            device.smooth = on;
            remember::save_device(id, Some(&device.choice()));
        }
    }
}

impl Sharing {
    /// Has device `index` show the cursor at `percent` of its size, and
    /// remembers it for the device.
    pub fn set_cursor(&mut self, index: usize, percent: u32) {
        let Some(device) = self.devices.get_mut(index) else {
            return;
        };
        let Some(id) = device.id.as_deref() else {
            return;
        };
        if device.cursor != percent && self.runner.command(&cursor_command(id, percent)).is_ok() {
            device.cursor = percent;
            remember_cursor(id, percent);
        }
    }
}

impl Sharing {
    /// Turns off or removes device `index`'s virtual screen without forgetting
    /// its pairing: while connected, pauses reconnects (`off`) so an open tab
    /// does not immediately re-create it; when already disconnected, unplugs
    /// any lingering virtual display (`unplug`) and clears the card.
    pub fn turn_off(&mut self, index: usize) {
        let Some((id, connected)) = self
            .devices
            .get(index)
            .and_then(|d| Some((d.id.clone()?, d.connected)))
        else {
            return;
        };
        if connected {
            if self.runner.command(&off_command(&id)).is_ok() {
                if let Some(device) = self.devices.get_mut(index) {
                    device.connected = false;
                    device.disabled = true;
                }
            }
        } else if self.runner.command(&unplug_command(&id)).is_ok() {
            self.devices.remove(index);
        }
    }

    /// Re-enables a screen previously turned off with [`Sharing::turn_off`].
    pub fn turn_on(&mut self, index: usize) {
        let Some(id) = self.devices.get(index).and_then(|d| d.id.clone()) else {
            return;
        };
        if self.runner.command(&on_command(&id)).is_ok() {
            if let Some(device) = self.devices.get_mut(index) {
                device.disabled = false;
            }
        }
    }
}

impl Sharing {
    /// Forgets device `index`: the sender no longer trusts it and lets go of
    /// its link, and it leaves the list, its settings with it; to connect
    /// again it must pair, with a new code.
    pub fn forget(&mut self, index: usize) {
        let Some(id) = self.devices.get(index).and_then(|d| d.id.clone()) else {
            return;
        };
        if self.runner.command(&format!("forget {id}")).is_ok() {
            self.devices.remove(index);
            forget_cursor(&id);
            remember::save_device(&id, None);
        }
    }
}

/// The scale the senders give device `name`'s monitor when none is chosen,
/// by the kind of device its name says, as they choose it
/// (`vitral_sender::command::default_scale`): 175 % on a tablet, 150 % on a
/// phone, 100 % elsewhere.
pub fn auto_scale(name: &str) -> u32 {
    let is = |word: &str| name.split_whitespace().any(|w| w == word);
    if is("tablet") || is("iPad") {
        175
    } else if is("Android") || is("iPhone") {
        150
    } else {
        100
    }
}

/// The file the cursor's size chosen for each device is kept in, a line a
/// device: `fingerprint=percent`.
const CURSORS: &str = "cursors";

/// The cursor's size remembered for device `id`, in percent, if one was
/// chosen for it.
fn remembered_cursor(id: &str) -> Option<u32> {
    crate::config::file(CURSORS)
        .and_then(|f| crate::config::read(&f))
        .and_then(|text| cursor_in(&text, id))
}

/// The cursor's size for device `name` when none was chosen, by the kind of
/// device its name says, as [`auto_scale`]: a phone shows the desktop
/// smallest, and its cursor at 180 %; a tablet at 150 %; others as the
/// computer does.
pub fn default_cursor(name: &str) -> u32 {
    match auto_scale(name) {
        150 => 180,
        175 => 150,
        _ => 100,
    }
}

/// Forgets the cursor's size chosen for device `id`.
fn forget_cursor(id: &str) {
    let Some(file) = crate::config::file(CURSORS) else {
        return;
    };
    let text = crate::config::read(&file).unwrap_or_default();
    crate::config::write(&file, &without_cursor(&text, id));
}

/// Remembers the cursor's size for device `id`.
fn remember_cursor(id: &str, percent: u32) {
    let Some(file) = crate::config::file(CURSORS) else {
        return;
    };
    let text = crate::config::read(&file).unwrap_or_default();
    crate::config::write(&file, &with_cursor(&text, id, percent));
}

/// The size `text` keeps for device `id`.
fn cursor_in(text: &str, id: &str) -> Option<u32> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == id)
        .and_then(|(_, value)| value.trim().parse().ok())
}

/// `text` with device `id`'s size set to `percent`.
fn with_cursor(text: &str, id: &str, percent: u32) -> String {
    without_cursor(text, id) + &format!("{id}={percent}\n")
}

/// `text` without device `id`'s size.
fn without_cursor(text: &str, id: &str) -> String {
    text.lines()
        .filter(|line| line.split_once('=').is_none_or(|(key, _)| key.trim() != id))
        .filter(|line| !line.trim().is_empty())
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The sender's command to turn off, unplug, or re-enable `id`'s screen.
fn off_command(id: &str) -> String {
    format!("off {id}")
}

fn unplug_command(id: &str) -> String {
    format!("unplug {id}")
}

fn on_command(id: &str) -> String {
    format!("on {id}")
}

/// The sender's command for device `id` to show the cursor at `percent`.
fn cursor_command(id: &str, percent: u32) -> String {
    format!("cursor {id} {percent}")
}

/// The sender's command for device `id`'s own monitor to run smooth or
/// not.
fn smooth_command(id: &str, on: bool) -> String {
    format!("smooth {id} {}", if on { "on" } else { "off" })
}

/// The sender's command for device `id`'s monitor to take the scale
/// `percent`, or the one for its kind of device.
fn scale_command(id: &str, percent: Option<u32>) -> String {
    let scale = percent.map_or_else(|| "auto".to_owned(), |p| p.to_string());
    format!("scale {id} {scale}")
}

/// The sender's command for device `id` to mirror a monitor that exists,
/// `monitor` if named, or to extend the desktop.
fn mode_command(id: &str, mirror: bool, monitor: Option<&str>) -> String {
    match (mirror, monitor) {
        (true, Some(monitor)) => format!("mode {id} mirror {monitor}"),
        (true, None) => format!("mode {id} mirror"),
        (false, _) => format!("mode {id} extend"),
    }
}

/// The commands that tell a sender that starts what was chosen for each
/// device of `all`: those that mirror, those whose sound is off, and those
/// whose own monitor runs smooth. The others are as the sender has them.
fn recalled_commands(all: &[(String, DeviceChoice)]) -> Vec<String> {
    let mut commands = Vec::new();
    for (id, choice) in all {
        if choice.mirror {
            commands.push(mode_command(id, true, choice.monitor.as_deref()));
        }
        if !choice.sound {
            commands.push(super::sound::switch_command(id, false));
        }
        if choice.smooth {
            commands.push(smooth_command(id, true));
        }
    }
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sender_is_told_how_a_device_shows_the_desktop() {
        assert_eq!(
            mode_command("03d8-074a", true, None),
            "mode 03d8-074a mirror"
        );
        assert_eq!(
            mode_command("03d8-074a", true, Some("HDMI-1")),
            "mode 03d8-074a mirror HDMI-1"
        );
        assert_eq!(
            mode_command("03d8-074a", false, None),
            "mode 03d8-074a extend"
        );
        assert_eq!(scale_command("03d8-074a", Some(175)), "scale 03d8-074a 175");
        assert_eq!(scale_command("03d8-074a", None), "scale 03d8-074a auto");
        assert_eq!(cursor_command("03d8-074a", 150), "cursor 03d8-074a 150");
        assert_eq!(smooth_command("03d8-074a", true), "smooth 03d8-074a on");
        assert_eq!(smooth_command("03d8-074a", false), "smooth 03d8-074a off");
        assert_eq!(off_command("03d8-074a"), "off 03d8-074a");
        assert_eq!(unplug_command("03d8-074a"), "unplug 03d8-074a");
        assert_eq!(on_command("03d8-074a"), "on 03d8-074a");
    }

    #[test]
    fn a_sender_that_starts_is_told_what_was_chosen_for_each_device() {
        let all = [
            (
                "a1".to_owned(),
                DeviceChoice {
                    mirror: true,
                    monitor: Some("HDMI-1".into()),
                    sound: false,
                    smooth: false,
                },
            ),
            ("b2".to_owned(), DeviceChoice::default()),
            (
                "d4".to_owned(),
                DeviceChoice {
                    smooth: true,
                    ..DeviceChoice::default()
                },
            ),
            (
                "c3".to_owned(),
                DeviceChoice {
                    mirror: true,
                    ..DeviceChoice::default()
                },
            ),
        ];
        assert_eq!(
            recalled_commands(&all),
            [
                "mode a1 mirror HDMI-1",
                "sound a1 off",
                "smooth d4 on",
                "mode c3 mirror"
            ]
        );
    }

    #[test]
    fn each_devices_cursor_size_is_kept_apart() {
        let text = with_cursor("", "a1", 150);
        let text = with_cursor(&text, "b2", 200);
        let text = with_cursor(&text, "a1", 120);
        assert_eq!(cursor_in(&text, "a1"), Some(120));
        assert_eq!(cursor_in(&text, "b2"), Some(200));
        assert_eq!(cursor_in(&text, "c3"), None);
        assert_eq!(text.lines().count(), 2);
        let forgotten = without_cursor(&text, "a1");
        assert_eq!(cursor_in(&forgotten, "a1"), None);
        assert_eq!(cursor_in(&forgotten, "b2"), Some(200));
    }

    #[test]
    fn a_phone_and_a_tablet_show_the_cursor_larger_by_default() {
        assert_eq!(default_cursor("Android · Chrome"), 180);
        assert_eq!(default_cursor("iPhone · Safari"), 180);
        assert_eq!(default_cursor("Android tablet · Chrome"), 150);
        assert_eq!(default_cursor("iPad · Safari"), 150);
        assert_eq!(default_cursor("Linux · Chrome"), 100);
    }
}
