// SPDX-License-Identifier: AGPL-3.0-only
//! Codes of the input a receiver sends: finger phases, the phases and unit
//! of a finger's scrolling, pen phases, buttons and value ranges, and
//! pointer buttons.

/// The phases of a finger in [`crate::Message::Touch`].
pub mod touch {
    /// The finger touched the screen.
    pub const DOWN: u8 = 0;
    /// The finger moved while touching.
    pub const MOVE: u8 = 1;
    /// The finger lifted.
    pub const UP: u8 = 2;
    /// The contact was cancelled without a lift, as by a system gesture.
    pub const CANCEL: u8 = 3;
    /// The highest phase this version defines.
    pub const LAST: u8 = CANCEL;
}

/// The phases and the unit of [`crate::Message::FingerScroll`].
pub mod finger_scroll {
    /// The finger moved: the content moves with it.
    pub const MOVE: u8 = 0;
    /// The finger lifted: the scrolling ends, and the program scrolled may
    /// go on by itself (kinetic scrolling).
    pub const END: u8 = 1;
    /// The highest phase this version defines.
    pub const LAST: u8 = END;
    /// Distances are in 1/`UNIT` of the output's pixels.
    pub const UNIT: i32 = 256;
}

/// A tablet pen in [`crate::Message::Pen`]: its phases, its buttons and the
/// ranges of its values. The decoder rejects values outside these ranges.
///
/// - `pressure`: how hard the tip presses, from 0 (not at all) to
///   [`MAX_PRESSURE`](pen::MAX_PRESSURE) (the most the pen measures).
/// - `tilt_x`, `tilt_y`: the angle between the pen and the screen's normal,
///   in degrees, projected on the screen's X axis (positive to the right)
///   and Y axis (positive downwards), each within
///   ±[`MAX_TILT`](pen::MAX_TILT). Both are 0 when the pen is upright or
///   the tilt is unknown.
/// - `twist`: the pen's clockwise rotation about its own axis, in degrees,
///   up to [`MAX_TWIST`](pen::MAX_TWIST); 0 when unknown.
/// - `buttons`: [`BARREL`](pen::BARREL) and [`ERASER`](pen::ERASER); other
///   bits are zero.
pub mod pen {
    /// The pen hovers near the screen without touching it.
    pub const HOVER: u8 = 0;
    /// The pen's tip touched the screen.
    pub const DOWN: u8 = 1;
    /// The pen moved, or its pressure changed, while touching.
    pub const MOVE: u8 = 2;
    /// The pen lifted; it may still hover.
    pub const UP: u8 = 3;
    /// The pen left the screen's detection range.
    pub const OUT: u8 = 4;
    /// The highest phase this version defines.
    pub const LAST: u8 = OUT;

    /// The barrel button is held.
    pub const BARREL: u8 = 1 << 0;
    /// The pen is used with its eraser end.
    pub const ERASER: u8 = 1 << 1;
    /// Every button bit this version defines.
    pub const BUTTONS: u8 = BARREL | ERASER;

    /// The highest pressure.
    pub const MAX_PRESSURE: u16 = u16::MAX;
    /// The largest tilt in either direction, in degrees.
    pub const MAX_TILT: i8 = 90;
    /// The largest twist, in degrees.
    pub const MAX_TWIST: u16 = 359;

    /// Returns true if a pen with these values may travel: a known phase,
    /// tilts and twist within their ranges, and no unknown button bit.
    #[must_use]
    pub fn valid(phase: u8, tilt_x: i8, tilt_y: i8, twist: u16, buttons: u8) -> bool {
        phase <= LAST
            && (-MAX_TILT..=MAX_TILT).contains(&tilt_x)
            && (-MAX_TILT..=MAX_TILT).contains(&tilt_y)
            && twist <= MAX_TWIST
            && buttons & !BUTTONS == 0
    }

    /// Returns true for the phases in which the pen touches the screen.
    #[must_use]
    pub fn touches(phase: u8) -> bool {
        phase == DOWN || phase == MOVE
    }
}

/// Linux input event codes of the pointer buttons
/// ([`crate::Message::PointerButton`]).
pub mod buttons {
    /// The left button (`BTN_LEFT`).
    pub const LEFT: u32 = 0x110;
    /// The right button (`BTN_RIGHT`).
    pub const RIGHT: u32 = 0x111;
    /// The middle button (`BTN_MIDDLE`).
    pub const MIDDLE: u32 = 0x112;
}
