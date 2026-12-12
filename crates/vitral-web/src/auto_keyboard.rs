// SPDX-License-Identifier: AGPL-3.0-only
//! When the page opens or closes the device's keyboard by itself, for the
//! computer's word that a text field on this device's screen has focus
//! (`TextFocus`, spec §5.21).
//!
//! The computer says a field has focus whoever focused it: a finger on this
//! device, or a mouse and a keyboard, as a window placed on this device's
//! screen and clicked with the computer's mouse. The keyboard is wanted
//! only in the first case, so the page opens it only if a touch on this
//! device's screen (a finger or a pen) touched or left the picture at most
//! [`ASKED_WITHIN`] before the focus, and only while the user leaves the
//! automatic keyboard on (the corner menu's switch). A mouse never opens
//! it, the device's own mouse or trackpad included: a device used with a
//! mouse is used with a keyboard too. The page closes, when the focus
//! goes, only a keyboard it opened itself: one the user opened stays until
//! the user closes it. A focus said again while the keyboard is open, as
//! while the user types on the device, leaves it open.

/// How long, in milliseconds, after the last touch on this device's screen
/// the computer's text focus still counts as asked for by this device.
///
/// The focus reaches the page some time after the tap that caused it: the
/// sender looks at the desktop every 300 ms (`LOOK_EVERY` of
/// `vitral-sender`), the desktop's answer (UI Automation, the GNOME
/// extension over D-Bus) and the program's own reaction to the click take
/// up to a few hundred more, and the link adds its latency both ways. Two
/// seconds covers a slow link or a busy program, while a click of the
/// computer's own mouse that close after a touch on the device is rare.
pub const ASKED_WITHIN: f64 = 2000.0;

/// What the page does with the device's keyboard for a text focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Opens the keyboard.
    Open,
    /// Closes the keyboard.
    Close,
    /// Leaves the keyboard as it is.
    Keep,
}

/// The last touch on this device's screen and whether the page opened the
/// keyboard itself.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct AutoKeyboard {
    /// When a finger or a pen last touched or left the picture, in
    /// milliseconds.
    last_touch: Option<f64>,
    /// The keyboard is open because the page opened it for a text focus.
    opened: bool,
}

impl AutoKeyboard {
    /// A pointer of kind `kind`, as a `PointerEvent`'s `pointerType` says
    /// it, touched or left the picture at `now`, in milliseconds. Only a
    /// finger (`"touch"`) or a pen (`"pen"`) counts; a mouse never does.
    pub fn pointer(&mut self, kind: &str, now: f64) {
        if matches!(kind, "touch" | "pen") {
            self.last_touch = Some(now);
        }
    }

    /// The device's keyboard closed, whoever closed it.
    pub fn closed(&mut self) {
        self.opened = false;
    }

    /// What to do with the device's keyboard when the computer says, at
    /// `now`, whether a text field on this device's screen has focus
    /// (`focused`), the keyboard being open (`open`) or not, and the
    /// automatic keyboard on (`on`) or off.
    ///
    /// Returns [`Act::Open`] for a focus that follows a touch on this
    /// device's screen by at most [`ASKED_WITHIN`], [`Act::Close`] for a focus lost while
    /// the keyboard the page opened is open, and [`Act::Keep`] otherwise.
    pub fn focus(&mut self, focused: bool, open: bool, on: bool, now: f64) -> Act {
        match (focused, open) {
            (true, false) if on && self.asked(now) => {
                self.opened = true;
                Act::Open
            }
            (false, true) if self.opened => {
                self.opened = false;
                Act::Close
            }
            _ => Act::Keep,
        }
    }

    /// True if the last touch came at most [`ASKED_WITHIN`] before `now`.
    /// A clock that went back counts as no touch.
    fn asked(&self, now: f64) -> bool {
        self.last_touch
            .is_some_and(|at| (0.0..=ASKED_WITHIN).contains(&(now - at)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_then_the_focus_opens_the_keyboard() {
        let mut k = AutoKeyboard::default();
        k.pointer("touch", 1000.0);
        assert_eq!(k.focus(true, false, true, 1400.0), Act::Open);
    }

    #[test]
    fn a_focus_with_no_touch_here_leaves_it_closed() {
        let mut k = AutoKeyboard::default();
        assert_eq!(k.focus(true, false, true, 5000.0), Act::Keep);
    }

    #[test]
    fn a_focus_long_after_the_last_tap_leaves_it_closed() {
        let mut k = AutoKeyboard::default();
        k.pointer("touch", 1000.0);
        assert_eq!(
            k.focus(true, false, true, 1000.0 + ASKED_WITHIN + 1.0),
            Act::Keep
        );
        assert_eq!(k.focus(true, false, true, 1000.0 + ASKED_WITHIN), Act::Open);
    }

    #[test]
    fn a_pen_counts_as_a_touch() {
        let mut k = AutoKeyboard::default();
        k.pointer("pen", 1000.0);
        assert_eq!(k.focus(true, false, true, 1500.0), Act::Open);
    }

    #[test]
    fn a_mouse_click_never_opens_it() {
        let mut k = AutoKeyboard::default();
        // The device's own mouse or trackpad, as the computer's.
        k.pointer("mouse", 1000.0);
        assert_eq!(k.focus(true, false, true, 1200.0), Act::Keep);
        // A mouse after an old touch does not make that touch recent.
        k.pointer("touch", 1000.0);
        k.pointer("mouse", 5000.0);
        assert_eq!(k.focus(true, false, true, 5200.0), Act::Keep);
    }

    #[test]
    fn a_clock_that_went_back_counts_as_no_touch() {
        let mut k = AutoKeyboard::default();
        k.pointer("touch", 5000.0);
        assert_eq!(k.focus(true, false, true, 4000.0), Act::Keep);
    }

    #[test]
    fn switched_off_the_page_never_opens_it() {
        let mut k = AutoKeyboard::default();
        k.pointer("touch", 1000.0);
        assert_eq!(k.focus(true, false, false, 1100.0), Act::Keep);
        // Nor closes the one the user opened.
        assert_eq!(k.focus(false, true, false, 1200.0), Act::Keep);
    }

    #[test]
    fn a_focus_kept_while_typing_leaves_it_open() {
        let mut k = AutoKeyboard::default();
        k.pointer("touch", 1000.0);
        assert_eq!(k.focus(true, false, true, 1200.0), Act::Open);
        // The user types for a while; the computer says the focus again.
        assert_eq!(k.focus(true, true, true, 60_000.0), Act::Keep);
        k.pointer("touch", 61_000.0);
        assert_eq!(k.focus(true, true, true, 61_100.0), Act::Keep);
    }

    #[test]
    fn the_focus_lost_closes_the_keyboard_the_page_opened() {
        let mut k = AutoKeyboard::default();
        k.pointer("touch", 1000.0);
        assert_eq!(k.focus(true, false, true, 1200.0), Act::Open);
        assert_eq!(k.focus(false, true, true, 9000.0), Act::Close);
        // Closed, it stays closed.
        assert_eq!(k.focus(false, false, true, 9100.0), Act::Keep);
    }

    #[test]
    fn the_focus_lost_leaves_open_the_keyboard_the_user_opened() {
        let mut k = AutoKeyboard::default();
        assert_eq!(k.focus(false, true, true, 1000.0), Act::Keep);
        // Opened by the page, closed by the user, opened by the user.
        k.pointer("touch", 2000.0);
        assert_eq!(k.focus(true, false, true, 2100.0), Act::Open);
        k.closed();
        assert_eq!(k.focus(false, true, true, 3000.0), Act::Keep);
    }

    #[test]
    fn the_focus_on_the_computers_own_mouse_after_a_tap_long_ago_stays_closed() {
        let mut k = AutoKeyboard::default();
        k.pointer("touch", 1000.0);
        assert_eq!(k.focus(true, false, true, 1300.0), Act::Open);
        assert_eq!(k.focus(false, true, true, 2000.0), Act::Close);
        k.closed();
        // The computer's own mouse focuses a field a minute later.
        assert_eq!(k.focus(true, false, true, 61_000.0), Act::Keep);
    }
}
