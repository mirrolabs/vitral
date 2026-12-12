// SPDX-License-Identifier: AGPL-3.0-only
//! A top-level window of the desktop as `crate::top_windows` reads it:
//! plain values, so that what is done with them is tested on every system.

/// A visible top-level window: what the system says of it, read once, so
/// that its corners come from the same moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopWindow {
    /// The window's handle, as a number: it stays while the window lives.
    pub id: u64,
    /// Its frame as the desktop composes it, without its shadow, in the
    /// desktop's physical pixels: left, top, right and bottom, the last two
    /// past its last column and row.
    pub frame: (i32, i32, i32, i32),
    /// Minimized: not shown, though visible.
    pub minimized: bool,
    /// Hidden by the desktop's composition though visible, as a window of
    /// another virtual desktop or an app the system suspended.
    pub cloaked: bool,
    /// Layered and transparent to the pointer: an overlay, often drawn
    /// with nothing opaque, which covers nothing.
    pub click_through: bool,
    /// A surface of the system's shell that never shows the video, by its
    /// window class ([`is_shell`]).
    pub shell: bool,
    /// Its window class, for the log; empty if it cannot be read.
    pub class: String,
}

/// The window classes of the shell's own surfaces that never show the
/// video: the taskbars, the notification area's overflow, and the desktop
/// behind every window.
///
/// Their content is the system's: icons lit as the pointer passes, a
/// clock, a selection rectangle drawn on the desktop. None is a film. A
/// taskbar 2560 by 84 pixels has some 240 tiles of 32 pixels, and its
/// hover animations changed enough of them to start and stop the video 40
/// times in 180 s.
const SHELL_CLASSES: [&str; 6] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Progman",
    "WorkerW",
];

/// The window classes of the shell's surfaces that open over the others:
/// the Start menu, the search, the flyouts and the notifications, and the
/// input switcher.
///
/// They play as video while they animate, as an app's window does, and
/// stay exact otherwise. The system keeps each one visible while it is
/// closed, hidden by the desktop's composition (cloaked), and shows it by
/// uncloaking it, so whether one is cloaked is read with each picture
/// ([`uncloaks`]). Remembered for 500 ms, it kept a Start menu's opening,
/// some 300 ms, out of the list: its tiles were the desktop's, which never
/// shows the video.
const FLYOUT_CLASSES: [&str; 3] = [
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "Shell_InputSwitchTopLevelWindow",
];

/// True if a top-level window of class `class` is a surface of the shell
/// that never shows the video.
pub fn is_shell(class: &str) -> bool {
    SHELL_CLASSES.contains(&class)
}

/// True if a top-level window of class `class` is shown by uncloaking it,
/// as the Start menu, the search and the flyouts are: its cloaking is not
/// kept from one picture to the next.
pub fn uncloaks(class: &str) -> bool {
    FLYOUT_CLASSES.contains(&class)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_taskbars_and_the_desktop_are_the_shells_and_an_app_is_not() {
        for class in [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "NotifyIconOverflowWindow",
            "Progman",
            "WorkerW",
        ] {
            assert!(is_shell(class), "{class}");
        }
        for class in [
            "Chrome_WidgetWin_1",
            "ApplicationFrameWindow",
            "CabinetWClass",
            "#32768",
            "",
        ] {
            assert!(!is_shell(class), "{class}");
        }
    }

    #[test]
    fn the_start_menu_and_the_flyouts_may_play_and_are_shown_by_uncloaking() {
        // The Start menu, the search and the flyouts, on Windows 10 and 11.
        for class in ["Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"] {
            assert!(!is_shell(class), "{class}");
            assert!(uncloaks(class), "{class}");
        }
        // A popup menu is created when it opens; the taskbar is never
        // cloaked.
        assert!(!uncloaks("#32768"));
        assert!(!uncloaks("Shell_TrayWnd"));
    }
}
