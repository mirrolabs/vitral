// SPDX-License-Identifier: AGPL-3.0-only
//! What a device asked for itself, from the menu of its own screen, as the
//! sender says it (`docs/bring-windows.md`): to extend the desktop or mirror
//! a monitor, its screen's scale, the main display. The sender has done it
//! already, as it would on this application's command; the application
//! takes it as its own choice for the device, shown in its window and
//! remembered for the next start, so that the next start does not undo it.
//!
//! The lines, after the program's name:
//!
//! ```text
//! device FINGERPRINT asks to extend the desktop
//! device FINGERPRINT asks to mirror MONITOR
//! device FINGERPRINT asks for a scale of PERCENT %
//! device FINGERPRINT asks for the scale of its kind
//! device FINGERPRINT asks to be the main display
//! device FINGERPRINT asks no longer to be the main display
//! ```

use super::{Device, Sharing};
use crate::remember;

/// What a device asked for itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Extend,
    Mirror(String),
    /// Its screen's scale, in percent, or the one for its kind (`None`).
    Scale(Option<u32>),
    Primary(bool),
}

/// The device, by its fingerprint, and what it asked, if `text` says so.
pub fn parse(text: &str) -> Option<(String, Asked)> {
    let (id, asked) = text.strip_prefix("device ")?.split_once(" asks ")?;
    let asked = match asked.trim() {
        "to extend the desktop" => Asked::Extend,
        "for the scale of its kind" => Asked::Scale(None),
        "to be the main display" => Asked::Primary(true),
        "no longer to be the main display" => Asked::Primary(false),
        other => match other.strip_prefix("to mirror ") {
            Some(monitor) if !monitor.contains(' ') => Asked::Mirror(monitor.to_owned()),
            Some(_) => return None,
            None => {
                let percent = other.strip_prefix("for a scale of ")?.strip_suffix(" %")?;
                Asked::Scale(Some(percent.parse().ok()?))
            }
        },
    };
    (!id.is_empty() && !id.contains(' ')).then(|| (id.to_owned(), asked))
}

/// Takes what `device` asked as the user's choice for it; true if it is a
/// choice that is remembered (how it shows the desktop).
pub fn take(device: &mut Device, asked: &Asked) -> bool {
    match asked {
        Asked::Extend => (device.mirror, device.monitor) = (false, None),
        Asked::Mirror(monitor) => (device.mirror, device.monitor) = (true, Some(monitor.clone())),
        Asked::Scale(percent) => {
            device.scale = *percent;
            return false;
        }
        // The sender keeps it while the device is there; nothing to show.
        Asked::Primary(_) => return false,
    }
    true
}

impl Sharing {
    /// A device asked for itself, by its fingerprint `id`.
    pub(super) fn asked(&mut self, id: &str, asked: &Asked) {
        let Some(device) = self
            .devices
            .iter_mut()
            .find(|d| d.id.as_deref() == Some(id))
        else {
            return;
        };
        if take(device, asked) {
            remember::save_device(id, Some(&device.choice()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_device_asked_is_read_from_the_sender_s_lines() {
        let read = |t: &str| parse(t).map(|(_, a)| a);
        assert_eq!(
            parse("device 03d8-074a asks to extend the desktop"),
            Some(("03d8-074a".into(), Asked::Extend))
        );
        assert_eq!(
            read(r"device a1 asks to mirror \\.\DISPLAY7"),
            Some(Asked::Mirror(r"\\.\DISPLAY7".into()))
        );
        assert_eq!(
            read("device a1 asks for a scale of 175 %"),
            Some(Asked::Scale(Some(175)))
        );
        assert_eq!(
            read("device a1 asks for the scale of its kind"),
            Some(Asked::Scale(None))
        );
        assert_eq!(
            read("device a1 asks to be the main display"),
            Some(Asked::Primary(true))
        );
        assert_eq!(
            read("device a1 asks no longer to be the main display"),
            Some(Asked::Primary(false))
        );
        // What the sender ignored, and other lines, are not.
        assert_eq!(read("device a1 asked to extend, as it does: ignored"), None);
        assert_eq!(read("device a1 asks for a scale of big %"), None);
        assert_eq!(read("device a1 asks to fly"), None);
        assert_eq!(read("audio: device a1 has no link that takes sound"), None);
    }

    #[test]
    fn what_a_device_asked_becomes_its_choice() {
        let mut device = Device {
            name: "Tablet".into(),
            id: Some("a1".into()),
            connected: true,
            mirror: false,
            monitor: None,
            scale: None,
            cursor: 100,
            usb: false,
            takes_sound: true,
            sound_on: true,
            smooth: false,
            disabled: false,
        };
        assert!(take(&mut device, &Asked::Mirror("HDMI-1".into())));
        assert_eq!(
            (device.mirror, device.monitor.as_deref()),
            (true, Some("HDMI-1"))
        );
        let choice = device.choice();
        assert!(choice.mirror && choice.monitor.as_deref() == Some("HDMI-1"));
        assert!(take(&mut device, &Asked::Extend));
        assert_eq!((device.mirror, device.monitor.as_deref()), (false, None));
        assert!(!take(&mut device, &Asked::Scale(Some(150))));
        assert_eq!(device.scale, Some(150));
        assert!(!take(&mut device, &Asked::Primary(true)));
    }
}
