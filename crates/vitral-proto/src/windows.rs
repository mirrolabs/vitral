// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's windows ([`crate::Message::WindowList`],
//! [`crate::Message::WindowRequest`]) and text-field focus
//! ([`crate::Message::TextFocus`]); spec §5.21.
//!
//! A receiver uses the window list to bring a window to its own screen or
//! to move it to another of the sender's screens.

/// The most windows one [`crate::Message::WindowList`] lists.
pub const MAX_WINDOWS: usize = 64;
/// The most screens one [`crate::Message::WindowList`] lists.
pub const MAX_LISTED_SCREENS: usize = 16;
/// The longest window title, in bytes.
pub const MAX_WINDOW_TITLE: usize = 128;
/// The longest application or screen name, in bytes.
pub const MAX_WINDOW_NAME: usize = 64;
/// The screen index of a window that is on none of the listed screens, and
/// of a receiver that shows none of them.
pub const NO_SCREEN: u8 = 0xff;

/// One of the sender's screens, as [`crate::Message::WindowList`] lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedScreen {
    /// The screen's name on the sender, such as its monitor's model or
    /// connector; at most [`MAX_WINDOW_NAME`] bytes.
    pub name: String,
    /// The receivers that show this screen, by the names they gave when
    /// they paired, or empty; at most [`MAX_WINDOW_NAME`] bytes.
    pub shown_on: String,
    /// This is the screen shown by the receiver the list is sent to.
    pub here: bool,
    /// This is the sender's main screen.
    pub primary: bool,
    /// The sender created this screen for a receiver, to extend its desktop,
    /// rather than it being one of the sender's own monitors.
    pub own: bool,
}

/// One window, as [`crate::Message::WindowList`] lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedWindow {
    /// The sender's identifier for the window, stable while the window
    /// exists; never a handle of the sender's system.
    pub id: u32,
    /// The window title; at most [`MAX_WINDOW_TITLE`] bytes.
    pub title: String,
    /// The window's application, if known, or empty; at most
    /// [`MAX_WINDOW_NAME`] bytes.
    pub app: String,
    /// The index of the window's screen in the list, or [`NO_SCREEN`].
    pub screen: u8,
    /// The window is minimised.
    pub minimized: bool,
    /// The window runs with higher privileges than the sender (Windows
    /// UIPI) and cannot be moved remotely.
    pub elevated: bool,
}

/// The actions of [`crate::Message::WindowRequest`].
pub mod window_request {
    /// Send the window list now.
    pub const LIST: u8 = 0;
    /// Bring window `id` to the screen of the requesting receiver.
    pub const BRING: u8 = 1;
    /// Move window `id` to screen `screen` of the last list.
    pub const MOVE: u8 = 2;
    /// The highest action this version defines.
    pub const LAST: u8 = MOVE;
}

/// Converts `text` to the form a window list carries: every control
/// character (such as a tab or line break) replaced by a space, leading and
/// trailing spaces removed, and the result cut at a character boundary to
/// at most `max` bytes.
#[must_use]
pub fn window_text(text: &str, max: usize) -> String {
    let plain: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let plain = plain.trim();
    let mut end = plain.len().min(max);
    while !plain.is_char_boundary(end) {
        end -= 1;
    }
    plain[..end].trim_end().to_owned()
}

/// Returns true if `text` may travel in a window list: at most `max` bytes
/// without control characters. Empty text is allowed.
#[must_use]
pub fn valid_window_text(text: &str, max: usize) -> bool {
    text.len() <= max && !text.chars().any(char::is_control)
}

/// Returns true if `screens` and `windows` may travel in
/// [`crate::Message::WindowList`]: lists and texts within their bounds, at
/// most one screen marked [`ListedScreen::here`], every window on a listed
/// screen or on [`NO_SCREEN`], and distinct window identifiers.
#[must_use]
pub fn valid_window_list(screens: &[ListedScreen], windows: &[ListedWindow]) -> bool {
    let name = |t: &str| valid_window_text(t, MAX_WINDOW_NAME);
    screens.len() <= MAX_LISTED_SCREENS
        && windows.len() <= MAX_WINDOWS
        && screens.iter().filter(|s| s.here).count() <= 1
        && screens.iter().all(|s| name(&s.name) && name(&s.shown_on))
        && windows.iter().all(|w| {
            valid_window_text(&w.title, MAX_WINDOW_TITLE)
                && name(&w.app)
                && (w.screen == NO_SCREEN || usize::from(w.screen) < screens.len())
        })
        && windows
            .iter()
            .enumerate()
            .all(|(i, w)| windows[..i].iter().all(|o| o.id != w.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_text_has_no_control_characters_and_keeps_its_bound() {
        assert_eq!(window_text("  a\tb\nc  ", 64), "a b c");
        // Cut at a character's boundary: "é" takes two bytes.
        assert_eq!(window_text("aé", 2), "a");
        assert_eq!(window_text(&"x".repeat(300), MAX_WINDOW_TITLE).len(), 128);
        assert!(valid_window_text(&window_text("a\u{7}b", 8), 8));
        assert!(!valid_window_text("a\u{7}b", 8));
        assert!(valid_window_text("", 0));
    }

    fn window(id: u32, screen: u8) -> ListedWindow {
        ListedWindow {
            id,
            title: "Notes".into(),
            app: String::new(),
            screen,
            minimized: false,
            elevated: false,
        }
    }

    fn screen(here: bool) -> ListedScreen {
        ListedScreen {
            name: "HDMI-1".into(),
            shown_on: String::new(),
            here,
            primary: false,
            own: false,
        }
    }

    #[test]
    fn a_window_list_is_checked_whole() {
        let screens = [screen(true), screen(false)];
        assert!(valid_window_list(&screens, &[window(1, 0), window(2, 1)]));
        assert!(valid_window_list(&screens, &[window(1, NO_SCREEN)]));
        assert!(valid_window_list(&[], &[]));
        assert!(!valid_window_list(&screens, &[window(1, 2)]), "no screen 2");
        assert!(!valid_window_list(&screens, &[window(1, 0), window(1, 1)]));
        assert!(!valid_window_list(&[screen(true), screen(true)], &[]));
        let many: Vec<_> = (0..=MAX_WINDOWS as u32).map(|i| window(i, 0)).collect();
        assert!(!valid_window_list(&screens, &many));
    }
}
