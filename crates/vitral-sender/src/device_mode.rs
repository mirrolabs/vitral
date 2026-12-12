// SPDX-License-Identifier: AGPL-3.0-only
//! How each device shows the desktop, as the application chose it
//! (`mode DEVICE mirror [MONITOR]`, `mode DEVICE extend`;
//! [`crate::command`]): with a monitor of its own, or mirroring one that
//! exists. A sender that extends gives each device a monitor of its own
//! unless it was told otherwise; one that mirrors shows every device the
//! monitor it was started with, unless it was told another.

use std::collections::HashMap;

/// What a device shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shows {
    /// A monitor of its own, added for it.
    Own,
    /// A monitor that exists: the one named, or, with `None`, the one the
    /// sender shows when none is named.
    Mirror(Option<String>),
}

/// What each device was told to show.
#[derive(Debug, Default)]
pub struct Choices {
    /// Whether devices extend the desktop unless told otherwise.
    extends: bool,
    /// The devices told to mirror, and the monitor named, if one was.
    mirrored: HashMap<String, Option<String>>,
}

impl Choices {
    /// No device told anything yet, for a sender that `extends` the
    /// desktop or mirrors it.
    pub fn new(extends: bool) -> Self {
        Self {
            extends,
            mirrored: HashMap::new(),
        }
    }

    /// What `device` shows.
    pub fn shows(&self, device: &str) -> Shows {
        match self.mirrored.get(device) {
            Some(monitor) => Shows::Mirror(monitor.clone()),
            None if self.extends => Shows::Own,
            None => Shows::Mirror(None),
        }
    }

    /// True if `device` mirrors a monitor that exists.
    pub fn mirrors(&self, device: &str) -> bool {
        self.shows(device) != Shows::Own
    }

    /// `device` is told to mirror (`monitor`, if named) or to extend.
    /// Returns true if what it shows changed: it is then let go of where it
    /// is, and comes back to the other. Told to extend where the desktop is
    /// not extended, it goes on mirroring the monitor shown to all.
    pub fn set(&mut self, device: &str, mirror: bool, monitor: Option<String>) -> bool {
        let before = self.shows(device);
        if mirror {
            self.mirrored.insert(device.to_owned(), monitor);
        } else {
            self.mirrored.remove(device);
        }
        self.shows(device) != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_extend_until_told_to_mirror_a_monitor() {
        let mut choices = Choices::new(true);
        assert_eq!(choices.shows("tablet"), Shows::Own);
        assert!(choices.set("tablet", true, None));
        assert_eq!(choices.shows("tablet"), Shows::Mirror(None));
        assert!(choices.mirrors("tablet"));
        // Another monitor: it moves there.
        assert!(choices.set("tablet", true, Some("HDMI-1".into())));
        assert_eq!(
            choices.shows("tablet"),
            Shows::Mirror(Some("HDMI-1".into()))
        );
        // Told the same again, it stays where it is.
        assert!(!choices.set("tablet", true, Some("HDMI-1".into())));
        assert!(choices.set("tablet", false, None));
        assert_eq!(choices.shows("tablet"), Shows::Own);
        assert_eq!(choices.shows("phone"), Shows::Own, "the others are left");
    }

    #[test]
    fn where_the_desktop_is_mirrored_a_device_may_mirror_another_monitor() {
        let mut choices = Choices::new(false);
        assert_eq!(choices.shows("tablet"), Shows::Mirror(None));
        assert!(!choices.set("tablet", false, None), "it cannot extend");
        assert!(choices.set("tablet", true, Some("eDP-1".into())));
        assert_eq!(choices.shows("tablet"), Shows::Mirror(Some("eDP-1".into())));
        assert!(choices.set("tablet", false, None));
        assert_eq!(choices.shows("tablet"), Shows::Mirror(None));
    }
}
