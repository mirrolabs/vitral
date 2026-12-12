// SPDX-License-Identifier: AGPL-3.0-only
//! How a receiver shows the sender's desktop, and what it may change for its
//! own screen ([`crate::Message::ScreenOptions`],
//! [`crate::Message::ScreenRequest`]; spec §5.21).

/// The scales a receiver may ask for its own screen, in percent. A request
/// for 0 asks for the sender's default for that kind of device.
pub const REQUEST_SCALES: [u16; 5] = [100, 125, 150, 175, 200];

/// How a receiver shows the desktop, in [`crate::Message::ScreenOptions`].
pub mod screen_mode {
    /// On a screen of its own that extends the desktop.
    pub const EXTEND: u8 = 0;
    /// As a mirror of one of the sender's screens.
    pub const MIRROR: u8 = 1;
    /// The highest mode this version defines.
    pub const LAST: u8 = MIRROR;
}

/// The flags of [`crate::Message::ScreenOptions`].
pub mod screen_flags {
    /// The receiver's screen is the sender's main display.
    pub const PRIMARY: u8 = 1;
    /// The receiver may ask for the scale of its screen.
    pub const CAN_SCALE: u8 = 2;
    /// The receiver may ask for its screen to become the main display.
    pub const CAN_PRIMARY: u8 = 4;
    /// Only integer scales (`100 %`, `200 %`) are supported on this desktop
    /// (e.g. GNOME without fractional scaling). Sent only when the receiver
    /// announced [`crate::caps::more::INTEGER_SCALE`].
    pub const INTEGER_SCALE: u8 = 8;
    /// Every flag this version defines.
    pub const ALL: u8 = PRIMARY | CAN_SCALE | CAN_PRIMARY | INTEGER_SCALE;
}

/// The actions of [`crate::Message::ScreenRequest`], with the `value` each
/// one takes.
pub mod screen_request {
    /// Extend the desktop with a screen of the receiver's own (`value` 0).
    pub const EXTEND: u8 = 0;
    /// Mirror screen `value` of the last window list.
    pub const MIRROR: u8 = 1;
    /// Set the scale of the receiver's screen: `value` is one of
    /// [`super::REQUEST_SCALES`], or 0 for the sender's default.
    pub const SCALE: u8 = 2;
    /// Make the receiver's screen the main display (`value` 1), or stop
    /// doing so (`value` 0).
    pub const PRIMARY: u8 = 3;
    /// The highest action this version defines.
    pub const LAST: u8 = PRIMARY;
}

/// Returns true if `value` is valid for `action` ([`screen_request`]).
#[must_use]
pub fn valid_screen_request(action: u8, value: u16) -> bool {
    match action {
        screen_request::EXTEND => value == 0,
        screen_request::MIRROR => usize::from(value) < crate::MAX_LISTED_SCREENS,
        screen_request::SCALE => value == 0 || REQUEST_SCALES.contains(&value),
        screen_request::PRIMARY => value <= 1,
        _ => false,
    }
}
