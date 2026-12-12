// SPDX-License-Identifier: AGPL-3.0-only
//! Vitral's GNOME Shell extension, kept installed for the user: through it
//! GNOME lists its windows, which devices may then bring to their screens
//! (`docs/bring-windows.md`).
//!
//! On GNOME, the application runs `vitral-display --update-gnome-extension`
//! in the background at every start, which installs or updates the
//! extension in the user's own folder where the copy there is missing,
//! older or different, and enables it unless the user turned it off: a
//! build of Vitral may change the extension without changing its own
//! version. GNOME runs a new
//! extension from the next login, so the window says, until GNOME runs it
//! or the user closes the notice, what the step is for and to restart or
//! log out once ([`crate::ui::extension`]): on the first screen and the
//! guide from the start, and on any screen once a device asks for the
//! windows. Nothing else waits for it: sharing works meanwhile. What it did
//! is remembered in the file `gnome-extension` ([`crate::config`]): the
//! version of Vitral it last ran for, and whether the notice still shows.

use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use vitral_transport::log_lines::ExtensionDone;

use crate::events::{self, ProgramEvent};

const FILE: &str = "gnome-extension";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What is remembered of the extension.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Remembered {
    /// The version of Vitral that last installed or found the extension.
    version: Option<String>,
    /// The extension was installed or updated, GNOME does not run it yet,
    /// and the user did not close the notice.
    notice: bool,
}

/// What `vitral-display --update-gnome-extension` answered: what it did,
/// and whether GNOME runs the extension.
type Answer = (ExtensionDone, bool);

/// The extension as the application keeps it.
#[derive(Default)]
pub struct GnomeExtension {
    remembered: Remembered,
    /// The answer to come, while `vitral-display` runs.
    answer: Option<Receiver<Option<Answer>>>,
    /// The answer came: whether GNOME runs the extension is known.
    checked: bool,
    /// A device asked for the windows since the application started.
    asked: bool,
}

impl GnomeExtension {
    /// Starts installing or updating the extension in the background, on
    /// GNOME; `wake` redraws the window once it is done. Elsewhere, does
    /// nothing.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        if !on_gnome() {
            return Self::default();
        }
        let remembered = load();
        let (send, answer) = mpsc::channel();
        let started = thread::Builder::new()
            .name("gnome-extension".into())
            .spawn(move || {
                let _ = send.send(update());
                wake();
            });
        Self {
            remembered,
            answer: started.is_ok().then_some(answer),
            ..Self::default()
        }
    }

    /// Takes in the answer, once `vitral-display` gave it.
    pub fn update(&mut self) {
        let Some(answer) = &self.answer else {
            return;
        };
        let Ok(said) = answer.try_recv() else {
            return;
        };
        self.answer = None;
        self.checked = true;
        // Without an answer, it is asked again at the next start.
        if let Some((done, running)) = said {
            self.remembered = after(&self.remembered, VERSION, done, running);
            save(&self.remembered);
        }
    }

    /// A device asked for the desktop's windows, which GNOME lists once it
    /// runs the extension: the notice may show.
    pub fn asked(&mut self) {
        self.asked = true;
    }

    /// True while the window says to restart or log out, on a screen whose
    /// foot is free (`free`: the first screen and the guide), or, once a
    /// device asked for the windows, on any.
    pub fn notice(&self, free: bool) -> bool {
        shows(&self.remembered, self.checked, free || self.asked)
    }

    /// The notice was closed, or GNOME runs the extension: the notice does
    /// not show again until the extension is installed or updated again.
    pub fn done(&mut self) {
        if closed(&mut self.remembered) {
            save(&self.remembered);
        }
    }
}

/// True if the notice shows: GNOME does not run the extension yet, as
/// found at this start (`checked`), the user did not close the notice, and
/// the screen has room for it or a device asked for the windows (`wanted`).
fn shows(remembered: &Remembered, checked: bool, wanted: bool) -> bool {
    checked && wanted && remembered.notice
}

/// The notice no longer shows; true if that changed what is remembered.
fn closed(remembered: &mut Remembered) -> bool {
    std::mem::take(&mut remembered.notice)
}

/// True on GNOME, as `XDG_CURRENT_DESKTOP` names it among its desktops
/// (`GNOME`, `ubuntu:GNOME`).
fn on_gnome() -> bool {
    cfg!(target_os = "linux")
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktops| names_gnome(&desktops))
}

/// True if the list of desktops `desktops`, separated by colons, has GNOME.
fn names_gnome(desktops: &str) -> bool {
    desktops
        .split(':')
        .any(|d| d.trim().eq_ignore_ascii_case("GNOME"))
}

/// What is remembered once `vitral-display` did `done` for `version`, and
/// GNOME runs the extension or not (`running`), after `before`.
///
/// The notice shows while the extension is enabled and GNOME does not run
/// it yet: just installed or updated, it runs from the next login. A copy
/// found as it is shows it the first time (`install.sh` installed it), or
/// while it showed before; not once the user closed it. It shows for none
/// the user turned off. A copy updated while GNOME runs an older one needs
/// no notice: the older one lists the windows until the next login.
fn after(before: &Remembered, version: &str, done: ExtensionDone, running: bool) -> Remembered {
    let waiting = match done {
        ExtensionDone::Installed | ExtensionDone::Updated => true,
        ExtensionDone::Current => before.version.is_none() || before.notice,
        ExtensionDone::NotEnabled => false,
    };
    Remembered {
        version: Some(version.to_owned()),
        notice: waiting && !running,
    }
}

/// Runs `vitral-display --update-gnome-extension`; its answer, or `None`
/// where it is not found or gave none.
fn update() -> Option<Answer> {
    let program = crate::runner::locate("vitral-display")?;
    let out = Command::new(program)
        .arg("--update-gnome-extension")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| match events::parse(line) {
            ProgramEvent::GnomeExtension(done, running) => Some((done, running)),
            _ => None,
        })
}

fn load() -> Remembered {
    crate::config::file(FILE)
        .and_then(|f| crate::config::read(&f))
        .map(|text| parse(&text))
        .unwrap_or_default()
}

fn save(remembered: &Remembered) {
    if let Some(file) = crate::config::file(FILE) {
        crate::config::write(&file, &text(remembered));
    }
}

/// The file's text: `version=0.1.0` and `notice=on`, one a line.
fn text(remembered: &Remembered) -> String {
    let mut text = String::new();
    if let Some(version) = &remembered.version {
        let version: String = version.chars().filter(|c| !c.is_control()).collect();
        text += &format!("version={version}\n");
    }
    if remembered.notice {
        text += "notice=on\n";
    }
    text
}

fn parse(text: &str) -> Remembered {
    let mut remembered = Remembered::default();
    for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
        match (name.trim(), value.trim()) {
            ("version", v) if !v.is_empty() => {
                remembered.version = Some(v.chars().take(64).collect());
            }
            ("notice", "on") => remembered.notice = true,
            _ => {}
        }
    }
    remembered
}

#[cfg(test)]
mod tests {
    use super::*;
    use ExtensionDone::{Current, Installed, NotEnabled, Updated};

    fn remembered(version: Option<&str>, notice: bool) -> Remembered {
        Remembered {
            version: version.map(str::to_owned),
            notice,
        }
    }

    #[test]
    fn the_notice_shows_after_an_install_until_gnome_runs_it() {
        let first = Remembered::default();
        let waiting = remembered(Some("0.2.0"), true);
        let quiet = remembered(Some("0.2.0"), false);
        // Installed or updated, by the application or by install.sh before
        // its first start, and not running yet: log out and back in.
        for done in [Installed, Updated, Current] {
            assert_eq!(after(&first, "0.2.0", done, false), waiting, "{done:?}");
        }
        // An update while GNOME runs the older copy, which lists windows.
        assert_eq!(after(&first, "0.2.0", Updated, true), quiet);
        // GNOME runs it since the last login: the notice goes for good.
        assert_eq!(after(&waiting, "0.2.0", Current, true), quiet);
        // Turned off by the user, or a GNOME it does not run on: nothing to
        // log in again for.
        assert_eq!(after(&waiting, "0.2.0", NotEnabled, false), quiet);
    }

    #[test]
    fn a_build_that_changes_the_extension_updates_it_and_says_to_log_in_again() {
        // The extension changed in a later build of the same version of
        // Vitral, after the user closed the notice of the first copy: the
        // copy is updated at the next start, and the notice shows again.
        let closed = remembered(Some("0.1.0"), false);
        assert_eq!(
            after(&closed, "0.1.0", Updated, false),
            remembered(Some("0.1.0"), true)
        );
        // The same copy found again: the notice stays closed.
        assert_eq!(after(&closed, "0.1.0", Current, false), closed);
    }

    #[test]
    fn the_notice_shows_at_start_and_when_a_device_asks_until_closed() {
        let mut now = after(&Remembered::default(), "0.2.0", Installed, false);
        let (on_first_screen, sharing) = (true, false);
        // Installed, GNOME not running it: said once the answer came, on
        // the first screen and the guide.
        assert!(
            !shows(&now, false, on_first_screen),
            "not before the answer"
        );
        assert!(shows(&now, true, on_first_screen));
        // While sharing, only once a device asks for the windows.
        let asked = true;
        assert!(!shows(&now, true, sharing));
        assert!(shows(&now, true, sharing || asked));
        // Closed by the user: it does not show again, and is remembered.
        assert!(closed(&mut now));
        assert!(!shows(&now, true, true));
        assert!(!closed(&mut now), "nothing more to remember");
        // The next start finds the same copy, still not run: the notice
        // stays closed, at start and when a device asks.
        let next = after(&now, "0.2.0", Current, false);
        assert!(!shows(&next, true, true));
        // GNOME runs the extension: never shown, whatever a device asks.
        assert!(!shows(&after(&next, "0.2.0", Current, true), true, true));
        // Turned off by the user: nothing to log in again for.
        assert!(!shows(
            &after(&next, "0.2.0", NotEnabled, false),
            true,
            true
        ));
    }

    #[test]
    fn what_is_remembered_comes_back() {
        for what in [
            remembered(None, false),
            remembered(Some("0.1.0"), false),
            remembered(Some("0.1.0"), true),
        ] {
            assert_eq!(parse(&text(&what)), what);
        }
        assert_eq!(
            parse("noise\nnotice=maybe\nversion=\n"),
            Remembered::default()
        );
    }

    #[test]
    fn gnome_is_found_among_the_desktops() {
        for desktops in ["GNOME", "ubuntu:GNOME", "pop:GNOME", "gnome"] {
            assert!(names_gnome(desktops), "{desktops}");
        }
        for desktops in ["KDE", "sway", "Hyprland", "labwc:wlroots", "XGNOME", ""] {
            assert!(!names_gnome(desktops), "{desktops}");
        }
    }
}
