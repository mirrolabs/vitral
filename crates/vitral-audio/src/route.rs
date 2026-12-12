// SPDX-License-Identifier: AGPL-3.0-only
//! Which device the sound plays on ([`Route`]): the one its user chose,
//! with the sound button of its page, and only that one (specification,
//! section 5.18).
//!
//! At first none plays. The device whose user asks for the sound gets it,
//! and the one that had it stops at once. Muting keeps the sound where it
//! is, silent. Nothing else moves it: not input, not a device that
//! connects, not a link that closes; a device that comes back gets its
//! sound back. A device whose sound the computer's user switched off
//! ([`switch`]) is never chosen.

use std::collections::HashSet;
use std::sync::Mutex;

use vitral_proto::audio_owner;

/// The devices whose sound the computer's user switched off, by their
/// identity (the fingerprint of their key).
static OFF: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Switches the sound of `device` on or off, as the application's
/// `sound DEVICE on|off` says: off, it is never chosen.
pub fn switch(device: &str, on: bool) {
    if let Ok(mut off) = OFF.lock() {
        let off = off.get_or_insert_with(HashSet::new);
        if on {
            off.remove(device);
        } else {
            off.insert(device.to_owned());
        }
    }
}

/// True if the sound of `device` is switched off.
pub fn switched_off(device: &str) -> bool {
    OFF.lock()
        .ok()
        .and_then(|off| off.as_ref().map(|off| off.contains(device)))
        .unwrap_or(false)
}

/// A device's link that takes audio.
#[derive(Debug, Clone)]
struct Link {
    id: u64,
    device: String,
    name: String,
}

/// The device the sound is on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Owner {
    device: String,
    name: String,
    muted: bool,
}

/// Where the sound goes.
#[derive(Debug, Default)]
pub struct Route {
    links: Vec<Link>,
    owner: Option<Owner>,
}

impl Route {
    /// A link of `device`, named `name`, opened; `id` tells it from others.
    pub fn join(&mut self, id: u64, device: &str, name: &str) {
        self.links.push(Link {
            id,
            device: device.to_owned(),
            name: name.to_owned(),
        });
        // A device that comes back under a new name is said so.
        if let Some(owner) = self.owner.as_mut().filter(|o| o.device == device) {
            owner.name = name.to_owned();
        }
    }

    /// The link `id` closed. The sound stays its device's.
    pub fn leave(&mut self, id: u64) {
        self.links.retain(|l| l.id != id);
    }

    /// The user of link `id` asked for the sound there (`play`), or muted
    /// it there.
    pub fn want(&mut self, id: u64, play: bool) {
        let Some(link) = self.links.iter().find(|l| l.id == id) else {
            return;
        };
        if switched_off(&link.device) {
            return;
        }
        if play {
            self.owner = Some(Owner {
                device: link.device.clone(),
                name: link.name.clone(),
                muted: false,
            });
        } else if let Some(owner) = self.owner.as_mut().filter(|o| o.device == link.device) {
            owner.muted = true;
        }
    }

    /// The computer's user asked for the sound on `device` (its identity):
    /// as when the user of its newest link asks for it there. False if the
    /// device has no link that takes audio.
    pub fn want_device(&mut self, device: &str) -> bool {
        let Some(id) = self.links.iter().rev().find(|l| l.device == device) else {
            return false;
        };
        self.want(id.id, true);
        true
    }

    /// The device the sound is on, by its identity and name, and whether
    /// it is muted there.
    pub fn owner(&self) -> Option<(&str, &str, bool)> {
        let owner = self.owner.as_ref()?;
        Some((&owner.device, &owner.name, owner.muted))
    }

    /// Forgets the owner if its sound was switched off since.
    pub fn check_switches(&mut self) {
        if self.owner.as_ref().is_some_and(|o| switched_off(&o.device)) {
            self.owner = None;
        }
    }

    /// The link the sound goes to now: the newest of the owner's, unless
    /// it is muted or none is open.
    pub fn target(&self) -> Option<u64> {
        let owner = self.owner.as_ref().filter(|o| !o.muted)?;
        self.links
            .iter()
            .rev()
            .find(|l| l.device == owner.device)
            .map(|l| l.id)
    }

    /// What link `id` is told of where the sound is
    /// ([`vitral_proto::Message::AudioOwner`]): its state and the owner's
    /// name.
    pub fn told(&self, id: u64) -> Option<(u8, String)> {
        let link = self.links.iter().find(|l| l.id == id)?;
        let name = self
            .owner
            .as_ref()
            .map_or(String::new(), |o| o.name.clone());
        let state = match &self.owner {
            _ if switched_off(&link.device) => audio_owner::OFF,
            Some(o) if o.device == link.device && o.muted => audio_owner::MUTED,
            Some(o) if o.device == link.device => audio_owner::HERE,
            _ => audio_owner::ELSEWHERE,
        };
        Some((state, name))
    }

    /// The links open, by their ids.
    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.links.iter().map(|l| l.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vitral_proto::audio_owner::{ELSEWHERE, HERE, MUTED, OFF};

    fn route() -> Route {
        let mut r = Route::default();
        r.join(1, "tablet-key", "Tablet");
        r.join(2, "phone-key", "Phone");
        r
    }

    #[test]
    fn no_device_plays_until_one_asks() {
        let r = route();
        assert_eq!(r.target(), None);
        assert_eq!(r.told(1), Some((ELSEWHERE, String::new())));
    }

    #[test]
    fn the_first_tap_takes_the_sound() {
        let mut r = route();
        r.want(2, true);
        assert_eq!(r.target(), Some(2));
        assert_eq!(r.told(2), Some((HERE, "Phone".into())));
        assert_eq!(r.told(1), Some((ELSEWHERE, "Phone".into())));
    }

    #[test]
    fn a_tap_elsewhere_moves_it_and_the_first_stops() {
        let mut r = route();
        r.want(1, true);
        r.want(2, true);
        assert_eq!(r.target(), Some(2));
        assert_eq!(r.told(1), Some((ELSEWHERE, "Phone".into())));
    }

    #[test]
    fn mute_keeps_the_owner() {
        let mut r = route();
        r.want(1, true);
        r.want(1, false);
        assert_eq!(r.target(), None);
        assert_eq!(r.told(1), Some((MUTED, "Tablet".into())));
        assert_eq!(r.told(2), Some((ELSEWHERE, "Tablet".into())));
        // Muting elsewhere changes nothing; unmuting plays again.
        r.want(2, false);
        assert_eq!(r.told(1), Some((MUTED, "Tablet".into())));
        r.want(1, true);
        assert_eq!(r.target(), Some(1));
    }

    #[test]
    fn the_owner_leaving_stops_the_sound_and_coming_back_resumes_it() {
        let mut r = route();
        r.want(1, true);
        r.leave(1);
        assert_eq!(r.target(), None, "stops; nothing else gets it");
        assert_eq!(r.told(2), Some((ELSEWHERE, "Tablet".into())));
        r.join(7, "tablet-key", "Tablet");
        assert_eq!(r.target(), Some(7));
    }

    #[test]
    fn nothing_moves_the_sound_without_a_tap() {
        let mut r = route();
        r.want(1, true);
        r.join(3, "laptop-key", "Laptop");
        r.leave(2);
        assert_eq!(r.target(), Some(1));
        // A second link of the owner gets it, the newest.
        r.join(4, "tablet-key", "Tablet");
        assert_eq!(r.target(), Some(4));
    }

    #[test]
    fn the_computer_moves_the_sound_as_the_device_s_own_tap_does() {
        let (mut by_tap, mut by_computer) = (route(), route());
        by_tap.want(1, true);
        by_tap.want(2, true);
        assert!(by_computer.want_device("tablet-key"));
        assert!(by_computer.want_device("phone-key"));
        assert_eq!(by_computer.target(), by_tap.target());
        for id in [1, 2] {
            assert_eq!(by_computer.told(id), by_tap.told(id));
        }
        assert_eq!(by_computer.owner(), Some(("phone-key", "Phone", false)));
        // Muted there, it plays again, as a tap there does.
        by_computer.want(2, false);
        assert_eq!(by_computer.owner(), Some(("phone-key", "Phone", true)));
        assert!(by_computer.want_device("phone-key"));
        assert_eq!(by_computer.target(), Some(2));
    }

    #[test]
    fn the_computer_moves_the_sound_to_the_device_s_newest_link() {
        let mut r = route();
        r.join(3, "tablet-key", "Tablet");
        assert!(r.want_device("tablet-key"));
        assert_eq!(r.target(), Some(3));
        // A device with no link that takes audio cannot have it.
        assert!(!r.want_device("laptop-key"));
        assert_eq!(r.target(), Some(3));
        r.leave(1);
        r.leave(3);
        assert!(!r.want_device("tablet-key"));
    }

    #[test]
    fn the_computer_cannot_give_the_sound_to_a_device_switched_off() {
        let mut r = Route::default();
        r.join(1, "silenced-key", "Speaker");
        switch("silenced-key", false);
        assert!(r.want_device("silenced-key"), "it has a link");
        assert_eq!(r.target(), None);
        assert_eq!(r.owner(), None);
        switch("silenced-key", true);
    }

    #[test]
    fn a_device_switched_off_is_never_chosen() {
        let mut r = Route::default();
        r.join(1, "switched-key", "Old phone");
        r.join(2, "other-key", "Tablet");
        r.want(1, true);
        switch("switched-key", false);
        r.check_switches();
        assert_eq!(r.target(), None);
        r.want(1, true);
        assert_eq!(r.target(), None, "ignored");
        assert_eq!(r.told(1), Some((OFF, String::new())));
        switch("switched-key", true);
        r.want(1, true);
        assert_eq!(r.target(), Some(1));
    }
}
