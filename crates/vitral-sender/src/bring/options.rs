// SPDX-License-Identifier: AGPL-3.0-only
//! How a device shows the desktop, and what it may change of it for itself
//! (`ScreenOptions`, `ScreenRequest`; spec section 5.21): extend the desktop
//! onto a screen of its own, or mirror one of the screens listed; its own
//! screen's scale; and whether that screen is the main display.
//!
//! What a device asks is done as Vitral's application has it done: the
//! request becomes the application's command for that device
//! ([`crate::command`]: `mode`, `scale`, `primary`), given to the program
//! ([`crate::order`]), and a line in the log tells the application, which
//! remembers the choice for the device as if made in its window:
//!
//! ```text
//! device FINGERPRINT asks to extend the desktop
//! device FINGERPRINT asks to mirror MONITOR
//! device FINGERPRINT asks for a scale of PERCENT %
//! device FINGERPRINT asks for the scale of its kind
//! device FINGERPRINT asks to be the main display      (or: no longer to be)
//! ```
//!
//! A device asks only for itself, and only by the screens of the list it
//! was told; a screen it was not told of, a scale or main display where the
//! program offers none, or a request that changes nothing is ignored.

use vitral_proto::{
    screen_flags, screen_mode, screen_request, Message, MAX_DIMENSION, MAX_LISTED_SCREENS,
    NO_SCREEN, SCREEN_SCALES,
};

use super::{Here, Published, Sent, Viewer};

impl Here {
    /// How `viewer` shows the desktop, as `ScreenOptions`.
    pub(super) fn options_for(
        &self,
        published: &Published,
        here: Option<&str>,
        viewer: Viewer<'_>,
    ) -> Message {
        let listed = &published.monitors[..published.monitors.len().min(MAX_LISTED_SCREENS)];
        let screen = listed
            .iter()
            .position(|m| Some(m.key.as_str()) == here)
            .map_or(NO_SCREEN, |i| i as u8);
        let (width, height) = viewer
            .size
            .filter(|&(w, h)| w <= MAX_DIMENSION && h <= MAX_DIMENSION)
            .unwrap_or((0, 0));
        let chosen = published
            .chosen
            .get(viewer.device)
            .copied()
            .unwrap_or_default();
        let scale = chosen
            .scale
            .and_then(|s| u16::try_from(s).ok())
            .filter(|s| SCREEN_SCALES.contains(s))
            .unwrap_or(0);
        let (scales, fractional, primaries) = self.desk.offers();
        let flag = |on: bool, bit: u8| if on && viewer.extends { bit } else { 0 };
        let integer_only = scales && !fractional && viewer.integer_scale;
        Message::ScreenOptions {
            mode: match viewer.extends {
                true => screen_mode::EXTEND,
                false => screen_mode::MIRROR,
            },
            screen,
            width,
            height,
            scale,
            flags: flag(chosen.primary, screen_flags::PRIMARY)
                | flag(scales, screen_flags::CAN_SCALE)
                | flag(primaries, screen_flags::CAN_PRIMARY)
                | flag(integer_only, screen_flags::INTEGER_SCALE),
        }
    }

    /// Does what `viewer` asked for itself with a `ScreenRequest`, checked
    /// when decoded ([`vitral_proto::valid_screen_request`]), by the list
    /// it was told; says in the log what it asked, or why it is ignored.
    pub(super) fn screen_request(
        &self,
        sent: &Sent,
        viewer: Viewer<'_>,
        here: Option<&str>,
        (action, value): (u8, u16),
    ) {
        let (program, device) = (self.desk.program(), viewer.device);
        let ignored = |why: &str| say!(program, "device {device} asked {why}: ignored");
        let (scales, _, primaries) = self.desk.offers();
        let (command, said) = match action {
            screen_request::EXTEND if viewer.extends => return ignored("to extend, as it does"),
            screen_request::EXTEND => (
                format!("mode {device} extend"),
                "to extend the desktop".to_owned(),
            ),
            screen_request::MIRROR => {
                let told = sent.told().and_then(|m| m.get(usize::from(value)));
                let Some(monitor) = told else {
                    return ignored(&format!(
                        "to mirror screen {value}, which it was not told of"
                    ));
                };
                if Some(monitor.key.as_str()) == here {
                    return ignored("to mirror the screen it shows");
                }
                (
                    format!("mode {device} mirror {}", monitor.key),
                    format!("to mirror {}", monitor.key),
                )
            }
            screen_request::SCALE if !(scales && viewer.extends) => {
                return ignored("for a scale, which is not offered to it")
            }
            screen_request::SCALE if value == 0 => (
                format!("scale {device} auto"),
                "for the scale of its kind".to_owned(),
            ),
            screen_request::SCALE => (
                format!("scale {device} {value}"),
                format!("for a scale of {value} %"),
            ),
            screen_request::PRIMARY if !(primaries && viewer.extends) => {
                return ignored("for the main display, which is not offered to it")
            }
            _ => {
                let on = value == 1;
                let said = if on { "to be" } else { "no longer to be" };
                (
                    format!("primary {device} {}", if on { "on" } else { "off" }),
                    format!("{said} the main display"),
                )
            }
        };
        say!(program, "device {device} asks {said}");
        self.desk.order(&command);
    }
}
