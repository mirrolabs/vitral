// SPDX-License-Identifier: AGPL-3.0-only
//! The desktop's windows, for a device to bring one to its screen or send it
//! to another of the computer's screens, and whether a text field has focus
//! on the screen a device shows (spec section 5.21, `caps::WINDOWS`).
//!
//! Each desktop says what it can through a [`Desktop`]: its monitors, the
//! windows a user would switch between, how to move one to a monitor, and,
//! where it knows, on which monitor a text field has the keyboard. The
//! [`Desk`] shared by a program's screens asks it a few times a second
//! while a device that takes the list is connected (`desk`), gives the
//! windows identifiers of its own (`ids`), holds a changed list until it
//! rests (`settle`), and moves the windows devices ask for, on a thread of
//! its own. Each screen tells its receivers what changed for them, from the
//! monitor it records ([`Here`], `list`).
//!
//! A device names only windows of the list and screens of the list: the
//! desktop's handles never travel, and a name this program did not give is
//! ignored.

mod desk;
mod ids;
mod link;
mod list;
mod options;
mod remember;
mod settle;

use std::sync::Arc;

pub use desk::{Chosen, Desk, Published};
pub use list::{Sent, Viewer};

use crate::Result;

/// What a desktop says of its windows, and how it moves them.
pub trait Desktop: Send + Sync {
    /// The desktop's monitors, in the order to list them.
    fn monitors(&self) -> Result<Vec<Monitor>>;
    /// The windows a user would switch between, topmost or most recently
    /// used first: not tool windows, menus or this program's own.
    fn windows(&self) -> Result<Vec<Window>>;
    /// Moves the window of `key`, as [`Desktop::windows`] gave it, to the
    /// monitor of `monitor`: shown again if it was minimised, within the
    /// monitor's usable area, and brought to the front.
    fn bring(&self, key: u64, monitor: &str) -> Result<()>;
    /// The monitor on which a text field has the keyboard, where the
    /// desktop says.
    fn text_focus(&self) -> Option<String> {
        None
    }
    /// Whether the program scales a device's own monitor as the device
    /// asks (`scale DEVICE ...`, [`crate::command`]).
    fn can_scale(&self) -> bool {
        false
    }
    /// Whether this desktop supports fractional scale factors (`125 %`, `150 %`,
    /// `175 %`) in addition to integer ones (`100 %`, `200 %`).
    fn fractional_scale(&self) -> bool {
        true
    }
    /// Whether the program makes a device's own monitor the main display as
    /// the device asks (`primary DEVICE ...`).
    fn can_make_primary(&self) -> bool {
        false
    }
}

/// A monitor of the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// What the desktop names it by: a connector (`HDMI-1`), an output of
    /// Sway, a device of Windows (`\\.\DISPLAY2`).
    pub key: String,
    /// What to call it for a person: its model where it says, else its key.
    pub name: String,
    /// It is the main display.
    pub primary: bool,
}

/// A window of the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// The desktop's own name for it, the same while it lives: never sent.
    pub key: u64,
    pub title: String,
    /// Its application, or empty.
    pub app: String,
    /// The key of its monitor, if it is on one.
    pub monitor: Option<String>,
    pub minimized: bool,
    /// Runs with higher privileges than the sender (Windows UIPI) and cannot
    /// be moved remotely.
    pub elevated: bool,
}

/// Which monitor a screen records, by its key, once known: a monitor added
/// for a device may be known only once the desktop placed it.
pub type Monitored = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// What a screen needs to give its receivers the window list: the desk, and
/// the monitor it records, which is "here" for them.
#[derive(Clone)]
pub struct Here {
    pub desk: Arc<Desk>,
    pub monitor: Monitored,
}

#[cfg(test)]
mod tests;
