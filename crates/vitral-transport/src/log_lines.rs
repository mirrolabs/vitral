// SPDX-License-Identifier: AGPL-3.0-only
//! Log lines that Vitral's application reads from the programs it runs.
//!
//! The application learns what a sender or receiver does from its log: the
//! page to show, the pairing code, the devices that pair and connect. Every
//! program writes those lines with the constants and helpers below, so that
//! rewording one changes it for the reader too. Each line is preceded by
//! the program's name and `": "`.

/// Precedes the address of the receiver page on the website.
pub const PAGE: &str = "on the receiving device, scan this code or open ";
/// Precedes the address of the receiver page served by the sender itself.
pub const LOCAL_PAGE: &str = "without the website, open ";
/// Begins the line that shows the pairing code ([`show_code`]).
pub const NEW_DEVICE: &str = "A new device wants to connect. ";
/// Precedes the six digits a receiver shows when a device pairs.
pub const SHOW_CODE: &str = "Pairing code:";
/// What a sender writes, without a line end, when it waits for a code.
pub const ASK_CODE: &str = "Pairing code shown on the receiver:";
/// Precedes the name and fingerprint of a device that just paired.
pub const PAIRED: &str = "paired with ";
/// Between a device's name and how it connected.
pub const CONNECTED: &str = " connected ";
/// After how a device connected, when that is over a USB cable.
pub const OVER_USB: &str = " over USB";
/// Precedes the features negotiated with a device that connected.
pub const FEATURES: &str = "features: ";
/// What a sender says once the desktop lists its windows, which devices may
/// then bring to their screens.
pub const WINDOWS_LISTED: &str = "devices may bring the desktop's windows to their screens";
/// Precedes why the desktop does not list its windows: sharing goes on,
/// without the windows offered to devices.
pub const WINDOWS_UNLISTED: &str = "devices are not offered the desktop's windows";
/// What a sender says when a device's user asks for the desktop's windows,
/// which the desktop lists only once the user logs in again
/// (`caps::more::WINDOWS_AFTER_LOGIN`): the application tells its user.
pub const WINDOWS_AFTER_LOGIN: &str =
    "a device asks for the desktop's windows, which come once you log in again";
/// Begins the line that says GNOME lists no windows for a moved one to be
/// copied: sharing goes on, sending the moved window again.
pub const GNOME_UNLISTED: &str = "GNOME tells no program where its windows are";
/// Precedes what `vitral-display --update-gnome-extension` did with Vitral's
/// GNOME Shell extension ([`gnome_extension`]).
pub const GNOME_EXTENSION: &str = "GNOME Shell extension: ";

/// What `vitral-display --update-gnome-extension` did with the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionDone {
    /// Written where none was, and enabled.
    Installed,
    /// Written over an older copy, and enabled.
    Updated,
    /// Left as it was, and enabled: the copy installed is the current one,
    /// or newer.
    Current,
    /// Written or left as it was, but not enabled: the user turned it, or
    /// every extension, off, GNOME Shell is a version it does not list, or
    /// GNOME's settings could not be read or changed.
    NotEnabled,
}

impl ExtensionDone {
    /// Every value, for the reader to find the one a line names.
    pub const ALL: [Self; 4] = [
        Self::Installed,
        Self::Updated,
        Self::Current,
        Self::NotEnabled,
    ];

    /// The word the line gives for it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Updated => "updated",
            Self::Current => "current",
            Self::NotEnabled => "not enabled",
        }
    }
}

/// The line that says what was `done` with the extension, and whether GNOME
/// Shell runs it now (`running`): "GNOME Shell extension: installed, not
/// running".
pub fn gnome_extension(done: ExtensionDone, running: bool) -> String {
    let runs = if running { "running" } else { "not running" };
    format!("{GNOME_EXTENSION}{}, {runs}", done.word())
}

/// What a [`gnome_extension`] line says, from the text after its
/// [`GNOME_EXTENSION`]: what was done, and whether GNOME Shell runs the
/// extension; `None` for any other text.
pub fn read_gnome_extension(text: &str) -> Option<(ExtensionDone, bool)> {
    let (done, runs) = text.trim().split_once(", ")?;
    let done = ExtensionDone::ALL.into_iter().find(|d| d.word() == done)?;
    match runs {
        "running" => Some((done, true)),
        "not running" => Some((done, false)),
        _ => None,
    }
}

/// The line that gives the receiver page's address on the website.
pub fn page(url: &str) -> String {
    format!("{PAGE}{url}")
}

/// The line that gives the address of the page the sender serves itself.
pub fn local_page(url: &str) -> String {
    format!("{LOCAL_PAGE}{url} (no video in the browser)")
}

/// The line that shows the pairing code, as `123 456`.
pub fn show_code(code: &str) -> String {
    let (a, b) = code.split_at(code.len().min(3));
    format!("{NEW_DEVICE}{SHOW_CODE}  {a} {b}")
}

/// The line that says a device `name`, whose key has `fingerprint`, paired.
pub fn paired(name: &str, fingerprint: &str) -> String {
    format!("{PAIRED}{name} ({fingerprint})")
}

/// The line that says a device connected through `to`, over a USB cable if
/// `usb`, with the `features` negotiated.
pub fn connected(name: &str, fingerprint: &str, to: &str, usb: bool, features: &str) -> String {
    let over = if usb { OVER_USB } else { "" };
    format!("{name} ({fingerprint}){CONNECTED}through {to}{over}, {FEATURES}{features}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_as_before() {
        assert_eq!(
            page("https://x/#a"),
            "on the receiving device, scan this code or open https://x/#a"
        );
        assert_eq!(
            local_page("http://10.0.0.2:7421"),
            "without the website, open http://10.0.0.2:7421 (no video in the browser)"
        );
        assert_eq!(
            show_code("123456"),
            "A new device wants to connect. Pairing code:  123 456"
        );
        assert_eq!(paired("tab", "ab12"), "paired with tab (ab12)");
        assert_eq!(
            connected("tab", "ab12", "a web browser", true, "input, opus"),
            "tab (ab12) connected through a web browser over USB, features: input, opus"
        );
    }

    #[test]
    fn the_extension_s_line_reads_back() {
        for done in ExtensionDone::ALL {
            for running in [false, true] {
                let line = gnome_extension(done, running);
                let text = line.strip_prefix(GNOME_EXTENSION).unwrap();
                assert_eq!(read_gnome_extension(text), Some((done, running)));
            }
        }
        assert_eq!(
            gnome_extension(ExtensionDone::Installed, false),
            "GNOME Shell extension: installed, not running"
        );
        assert_eq!(read_gnome_extension("installed, maybe"), None);
        assert_eq!(read_gnome_extension("eaten, running"), None);
        assert_eq!(read_gnome_extension(""), None);
    }
}
