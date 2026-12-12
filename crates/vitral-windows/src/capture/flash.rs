// SPDX-License-Identifier: AGPL-3.0-only
//! Black flashes: Windows Graphics Capture sometimes hands over a black
//! picture for an instant, as the Start menu opens or a video starts. Such a
//! picture, right after one that was not black, is held back; if no other
//! picture follows within [`SETTLE`], the screen really turned black and the
//! held picture is recorded then. A screen that is dark already, such as a
//! terminal, is never held back: each of its pictures is recorded at once.
//!
//! A monitor just made is blank until the system first draws it, black or
//! of one other colour: a tablet showed a white screen before its desktop.
//! Its blank pictures are never recorded before a picture of the desktop:
//! the black picture recorded for it stays ([`super::first_picture`]),
//! however long the system takes to draw it, 6 s once on a tablet.

use std::time::Duration;

use vitral_sender::screen::pixels::Blank;

/// The most black pictures held back in a row: a flash is shorter.
pub const HOLD_BLACK: u32 = 6;
/// How long a held black picture waits for a picture after it.
pub const SETTLE: Duration = Duration::from_millis(150);
/// The same, before any picture was recorded: Windows Explorer can take 1.5–2 s
/// to paint the wallpaper and taskbar onto a brand-new virtual monitor.
pub const FIRST_SETTLE: Duration = Duration::from_millis(2500);

/// Whether pictures are being held back, and the number of the newest.
#[derive(Debug, Default)]
pub struct Flash {
    /// The last picture recorded was not black.
    after_color: bool,
    /// Black pictures held back since the last one recorded.
    held: u32,
    /// The number of the newest picture.
    newest: u64,
    /// A picture was recorded.
    started: bool,
}

impl Flash {
    /// A picture arrived, `blank` or not. Returns its number, and true to
    /// record it now, false to hold it back ([`Flash::settled`]): a black
    /// picture after one that was not, or a blank one of any colour before
    /// any picture was recorded.
    pub fn arrived(&mut self, blank: Blank) -> (u64, bool) {
        self.newest += 1;
        let black = blank == Blank::Black;
        let flash = if self.started {
            black && self.after_color
        } else {
            blank != Blank::No
        };
        // Before the desktop, however many blank pictures come.
        if flash && (!self.started || self.held < HOLD_BLACK) {
            self.held += 1;
            return (self.newest, false);
        }
        self.held = 0;
        self.after_color = !black;
        self.started = true;
        (self.newest, true)
    }

    /// True once a picture was recorded: before, a held picture waits for
    /// the desktop, not for [`Flash::wait`].
    pub fn started(&self) -> bool {
        self.started
    }

    /// How long a picture held back now waits for one after it.
    pub fn wait(&self) -> Duration {
        if self.started {
            SETTLE
        } else {
            FIRST_SETTLE
        }
    }

    /// [`SETTLE`] after held picture `number`: true if no picture came
    /// since, so that it is recorded, and the screen is dark from then on.
    /// Before any picture was recorded, a blank one never is.
    pub fn settled(&mut self, number: u64) -> bool {
        if number != self.newest || self.held == 0 || !self.started {
            return false;
        }
        self.held = 0;
        self.after_color = false;
        self.started = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flash_after_a_picture_is_held_back() {
        let mut f = Flash::default();
        assert_eq!(f.arrived(Blank::No), (1, true));
        assert_eq!(f.arrived(Blank::Black), (2, false));
        // The picture after the flash is recorded; the flash never is.
        assert_eq!(f.arrived(Blank::No), (3, true));
        assert!(!f.settled(2));
    }

    #[test]
    fn a_screen_that_turns_black_shows_once_settled() {
        let mut f = Flash::default();
        f.arrived(Blank::No);
        assert_eq!(f.arrived(Blank::Black), (2, false));
        assert!(f.settled(2), "nothing came after it");
        // Dark from then on: every picture is recorded at once.
        for n in 3..20 {
            assert_eq!(f.arrived(Blank::Black), (n, true));
        }
    }

    #[test]
    fn a_dark_screen_changing_quickly_is_held_a_few_pictures_at_most() {
        let mut f = Flash::default();
        f.arrived(Blank::No);
        let held = (0..20).filter(|_| !f.arrived(Blank::Black).1).count();
        assert_eq!(held as u32, HOLD_BLACK);
    }

    #[test]
    fn a_monitor_just_made_shows_no_black_before_its_desktop() {
        // Black, then the desktop: the black is never recorded.
        let mut f = Flash::default();
        assert_eq!(f.wait(), FIRST_SETTLE);
        assert_eq!(f.arrived(Blank::Black), (1, false));
        assert_eq!(f.arrived(Blank::No), (2, true));
        assert!(!f.settled(1));
        assert_eq!(f.wait(), SETTLE);
        // White, then the desktop: the white is never recorded either. Once
        // a picture was recorded, a white one is a picture.
        let mut f = Flash::default();
        assert_eq!(f.arrived(Blank::OneColour), (1, false));
        assert_eq!(f.wait(), FIRST_SETTLE);
        assert_eq!(f.arrived(Blank::No), (2, true));
        assert_eq!(f.arrived(Blank::OneColour), (3, true));
        // A monitor not drawn yet: its blank pictures are never recorded,
        // however many come and however long, until the desktop.
        let mut f = Flash::default();
        for n in 1..=20 {
            assert_eq!(f.arrived(Blank::OneColour), (n, false));
        }
        assert!(!f.settled(20));
        assert_eq!(f.arrived(Blank::No), (21, true));
        assert_eq!(f.arrived(Blank::Black), (22, false));
    }
}
