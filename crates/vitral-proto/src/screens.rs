// SPDX-License-Identifier: AGPL-3.0-only
//! The screens of a receiver with several monitors
//! ([`crate::Message::Screens`], spec §5.19).

use std::ops::RangeInclusive;

/// The most screens one [`crate::Message::Screens`] announces.
pub const MAX_SCREENS: usize = 16;
/// The scales a screen may announce, in percent.
pub const SCREEN_SCALES: RangeInclusive<u16> = 50..=400;

/// One screen of a receiver: a monitor attached to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Screen {
    /// The receiver's identifier for the screen, unique among its screens.
    /// A sender that creates an output for the screen uses this identifier
    /// as the output's.
    pub id: u16,
    /// Width in pixels, 1 to [`crate::MAX_DIMENSION`].
    pub width: u32,
    /// Height in pixels, 1 to [`crate::MAX_DIMENSION`].
    pub height: u32,
    /// How much the receiver's own desktop enlarges what it draws on this
    /// screen, in percent ([`SCREEN_SCALES`]): 100 for none, 200 for twice.
    pub scale: u16,
    /// Horizontal position of the top-left corner in the receiver's desktop,
    /// in pixels.
    pub x: i32,
    /// Vertical position of the top-left corner in the receiver's desktop,
    /// in pixels.
    pub y: i32,
}

/// Returns true if `screens` may travel in [`crate::Message::Screens`]: 1
/// to [`MAX_SCREENS`] screens, each of a valid size and scale, with distinct
/// identifiers.
#[must_use]
pub fn valid_screens(screens: &[Screen]) -> bool {
    let size = |v: u32| (1..=crate::MAX_DIMENSION).contains(&v);
    (1..=MAX_SCREENS).contains(&screens.len())
        && screens
            .iter()
            .all(|s| size(s.width) && size(s.height) && SCREEN_SCALES.contains(&s.scale))
        && screens
            .iter()
            .enumerate()
            .all(|(i, s)| screens[..i].iter().all(|o| o.id != s.id))
}

/// The order, left to right, in which a sender places a receiver's screens.
///
/// 1. The first screen announced, the receiver's main screen.
/// 2. The others by their position on the receiver's desktop: left to
///    right, then top to bottom, then by identifier.
#[must_use]
pub fn placement_order(screens: &[Screen]) -> Vec<Screen> {
    let Some((first, rest)) = screens.split_first() else {
        return Vec::new();
    };
    let mut rest = rest.to_vec();
    rest.sort_by_key(|s| (s.x, s.y, s.id));
    std::iter::once(*first).chain(rest).collect()
}
