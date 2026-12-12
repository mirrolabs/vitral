// SPDX-License-Identifier: AGPL-3.0-only
//! What is open on the sharing screen: the settings of one device at a
//! time, under its card, with the rest of them folded under "More
//! options" until asked for; and the small menu of the header.

use eframe::egui::{Id, Ui};

/// The settings open, if any, and whether their "More options" are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Panels {
    /// The fingerprint of the device whose settings are open.
    open: Option<String>,
    /// Whether its "More options" are unfolded.
    more: bool,
}

impl Panels {
    /// As for pictures of the window: `first`'s settings open, with their
    /// "More options" if `more`.
    pub fn opened(first: Option<&str>, more: bool) -> Self {
        Self {
            open: first.map(str::to_owned),
            more: more && first.is_some(),
        }
    }

    /// Whether device `id`'s settings are open.
    pub fn is_open(&self, id: &str) -> bool {
        self.open.as_deref() == Some(id)
    }

    /// Whether device `id`'s "More options" are unfolded.
    pub fn more(&self, id: &str) -> bool {
        self.is_open(id) && self.more
    }

    /// A click on device `id`'s card: its settings open, closing those of
    /// another, folded; or close, if they were open.
    pub fn toggle(&mut self, id: &str) {
        if self.is_open(id) {
            self.open = None;
        } else {
            self.open = Some(id.to_owned());
        }
        self.more = false;
    }

    /// A click on "More options" of the settings open.
    pub fn toggle_more(&mut self) {
        if self.open.is_some() {
            self.more = !self.more;
        }
    }

    /// Closes the settings of a device that is no longer listed, as one
    /// forgotten.
    pub fn keep<'a>(&mut self, listed: impl IntoIterator<Item = &'a str>) {
        let open = self.open.as_deref();
        if open.is_some() && !listed.into_iter().any(|id| Some(id) == open) {
            *self = Self::default();
        }
    }

    /// The panels as the window keeps them, or `initial` the first time.
    pub fn load(ui: &Ui, initial: impl FnOnce() -> Self) -> Self {
        ui.data(|d| d.get_temp::<Self>(key()))
            .unwrap_or_else(initial)
    }

    /// Keeps the panels for the next frame.
    pub fn store(self, ui: &Ui) {
        ui.data_mut(|d| d.insert_temp(key(), self));
    }
}

fn key() -> Id {
    Id::unique("vitral device panels")
}

/// What happened to a menu of the window in one frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuFrame {
    /// Its button was clicked.
    pub clicked: bool,
    /// The user clicked outside the open menu.
    pub elsewhere: bool,
    /// The user pressed Escape.
    pub escape: bool,
    /// The user chose one of its items, one that closes the menu.
    pub chosen: bool,
}

impl MenuFrame {
    /// Whether the menu is open after this frame, `open` before it: its
    /// button toggles it; a click elsewhere, Escape or a choice closes it.
    pub fn open_after(self, open: bool) -> bool {
        if self.clicked {
            return !open;
        }
        open && !(self.elsewhere || self.escape || self.chosen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_device_is_open_at_a_time() {
        let mut panels = Panels::default();
        assert!(!panels.is_open("a1"));
        panels.toggle("a1");
        assert!(panels.is_open("a1") && !panels.is_open("b2"));
        panels.toggle("b2");
        assert!(panels.is_open("b2") && !panels.is_open("a1"));
        panels.toggle("b2");
        assert_eq!(panels, Panels::default());
    }

    #[test]
    fn more_options_start_folded_for_each_device() {
        let mut panels = Panels::default();
        // Nothing to unfold while no settings are open.
        panels.toggle_more();
        assert_eq!(panels, Panels::default());
        panels.toggle("a1");
        assert!(!panels.more("a1"));
        panels.toggle_more();
        assert!(panels.more("a1") && !panels.more("b2"));
        // Another device's settings open folded, and so do these again.
        panels.toggle("b2");
        assert!(!panels.more("b2"));
        panels.toggle("a1");
        assert!(!panels.more("a1"));
    }

    #[test]
    fn a_device_gone_closes_its_settings() {
        let mut panels = Panels::opened(Some("a1"), true);
        assert!(panels.more("a1"));
        panels.keep(["a1", "b2"]);
        assert!(panels.is_open("a1"));
        panels.keep(["b2"]);
        assert_eq!(panels, Panels::default());
        assert_eq!(Panels::opened(None, true), Panels::default());
    }

    #[test]
    fn the_menu_opens_and_closes() {
        let nothing = MenuFrame::default();
        let clicked = MenuFrame {
            clicked: true,
            ..nothing
        };
        assert!(clicked.open_after(false));
        assert!(!clicked.open_after(true));
        assert!(nothing.open_after(true));
        assert!(!nothing.open_after(false));
        for closes in [
            MenuFrame {
                elsewhere: true,
                ..nothing
            },
            MenuFrame {
                escape: true,
                ..nothing
            },
            MenuFrame {
                chosen: true,
                ..nothing
            },
        ] {
            assert!(!closes.open_after(true));
        }
    }
}
