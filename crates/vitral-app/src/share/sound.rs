// SPDX-License-Identifier: AGPL-3.0-only
//! Where the computer's sound plays: on one device at a time, the one its
//! user chose with the page's button or the computer's user chose here
//! (`sound DEVICE here`), as the sender says (`docs/audio.md`); and which
//! devices may play it (`sound DEVICE on|off`), remembered.

use super::{Device, Sharing};
use crate::events::SoundAt;
use crate::remember;

/// The sound as a device's row shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    /// It plays there.
    Plays,
    /// It is there, muted.
    Muted,
}

impl Sharing {
    /// The sound on `device`, if it is there.
    pub fn sound_of(&self, device: &Device) -> Option<Sound> {
        sound_on(&self.sound_at, device.id.as_deref())
    }

    /// Has the sound play on device `index`, as its page's button does.
    pub fn play_here(&mut self, index: usize) {
        let Some(device) = self.devices.get(index) else {
            return;
        };
        if let (Some(id), true) = (device.id.as_deref(), device.sound_on) {
            let _ = self.runner.command(&format!("sound {id} here"));
        }
    }

    /// Lets device `index` play the sound, or never (`on` false), and
    /// remembers it for the device.
    pub fn set_sound_on(&mut self, index: usize, on: bool) {
        let Some(device) = self.devices.get_mut(index) else {
            return;
        };
        let Some(id) = device.id.as_deref() else {
            return;
        };
        if device.sound_on != on && self.runner.command(&switch_command(id, on)).is_ok() {
            device.sound_on = on;
            remember::save_device(id, Some(&device.choice()));
        }
    }

    /// The sender said device `id` has no link that takes the sound.
    pub(super) fn no_sound(&mut self, id: &str) {
        for device in self.devices.iter_mut() {
            if device.id.as_deref() == Some(id) {
                device.takes_sound = false;
            }
        }
    }
}

/// The sound on the device `id`, where the sound is `at`.
fn sound_on(at: &SoundAt, id: Option<&str>) -> Option<Sound> {
    let id = id?;
    match at {
        SoundAt::Plays(on) if on == id => Some(Sound::Plays),
        SoundAt::Muted(on) if on == id => Some(Sound::Muted),
        _ => None,
    }
}

/// The sender's command that lets device `id` play the sound, or never.
pub(super) fn switch_command(id: &str, on: bool) -> String {
    let on = if on { "on" } else { "off" };
    format!("sound {id} {on}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_shows_on_its_device_only() {
        let plays = SoundAt::Plays("a1".into());
        assert_eq!(sound_on(&plays, Some("a1")), Some(Sound::Plays));
        assert_eq!(sound_on(&plays, Some("b2")), None);
        assert_eq!(sound_on(&plays, None), None);
        let muted = SoundAt::Muted("a1".into());
        assert_eq!(sound_on(&muted, Some("a1")), Some(Sound::Muted));
        assert_eq!(sound_on(&SoundAt::Nowhere, Some("a1")), None);
        assert_eq!(switch_command("a1", false), "sound a1 off");
        assert_eq!(switch_command("a1", true), "sound a1 on");
    }
}
