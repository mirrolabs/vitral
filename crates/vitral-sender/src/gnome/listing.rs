// SPDX-License-Identifier: AGPL-3.0-only
//! GNOME's windows, for a device to bring one to its screen or send it to
//! another ([`crate::bring`]), as Vitral's GNOME Shell extension lists and
//! moves them (`crates/vitral-display/gnome-extension`,
//! `docs/bring-windows.md`); the monitors as GNOME's display configuration
//! names them, by connector.
//!
//! The extension lists the windows Alt+Tab switches between, the most
//! recently used first, with the monitor of each among the connectors it is
//! given; moves one to a monitor as the user could; and says on which
//! monitor the focused window has a text field with the keyboard (its input
//! method's focus). An extension installed before it did, which answers
//! only `GetWindows`, lists nothing here: the log says to install it again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;

use super::placement;
use super::windows::NAME;
use crate::bring::{Desktop, Monitor, Window};
use crate::Result;

const PATH: &str = "/com/mirrolabs/Vitral/Windows";

/// A window as the extension lists it: identifier, title, application,
/// whether minimised, and its monitor's index among the connectors given,
/// or -1.
type Listed = (u64, String, String, bool, i32);

/// GNOME's windows, through the extension.
pub struct Listing {
    connection: Connection,
    extension: Proxy<'static>,
    /// The connectors of the monitors last listed, which the extension's
    /// monitor indices refer to.
    connectors: Mutex<Vec<String>>,
    /// Whether GNOME's current modes offer fractional scales (`125`–`175 %`).
    fractional: AtomicBool,
}

impl Listing {
    /// GNOME's windows, over a connection of its own to the session bus.
    pub fn new() -> Result<Self> {
        let connection = Connection::session()?;
        let extension = zbus::blocking::proxy::Builder::new(&connection)
            .destination(NAME)?
            .path(PATH)?
            .interface(NAME)?
            .cache_properties(CacheProperties::No)
            .build()?;
        Ok(Self {
            connection,
            extension,
            connectors: Mutex::default(),
            fractional: AtomicBool::new(false),
        })
    }

    /// The connectors last listed, listed now if none were.
    fn connectors(&self) -> Result<Vec<String>> {
        let known = self
            .connectors
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        if !known.is_empty() {
            return Ok(known);
        }
        Ok(self.monitors()?.into_iter().map(|m| m.key).collect())
    }
}

/// What to say when the extension does not answer.
fn unanswered(e: zbus::Error) -> Box<dyn std::error::Error + Send + Sync> {
    format!(
        "Vitral's GNOME Shell extension does not list windows ({e}); \
         Vitral's application installs its current version, as \
         `vitral-display --install-gnome-extension` does, and GNOME runs it once you \
         log out and back in"
    )
    .into()
}

impl Desktop for Listing {
    fn monitors(&self) -> Result<Vec<Monitor>> {
        let (found, fractional) = placement::monitors_and_fractional_on(&self.connection)?;
        self.fractional.store(fractional, Ordering::Relaxed);
        let monitors: Vec<Monitor> = found
            .into_iter()
            .map(|m| Monitor {
                name: if m.model.is_empty() {
                    m.id.clone()
                } else {
                    m.model
                },
                key: m.id,
                primary: m.primary,
            })
            .collect();
        {
            let mut connectors = crate::lock(&self.connectors);
            *connectors = monitors.iter().map(|m| m.key.clone()).collect();
        }
        Ok(monitors)
    }

    fn windows(&self) -> Result<Vec<Window>> {
        let connectors = self.connectors()?;
        let listed: Vec<Listed> = self
            .extension
            .call("ListWindows", &(&connectors,))
            .map_err(unanswered)?;
        Ok(windows_of(listed, &connectors))
    }

    fn bring(&self, key: u64, monitor: &str) -> Result<()> {
        let moved: bool = self.extension.call("MoveWindow", &(key, monitor))?;
        match moved {
            true => Ok(()),
            false => Err(format!("GNOME has no such window, or no monitor {monitor}").into()),
        }
    }

    fn text_focus(&self) -> Option<String> {
        let connectors = self.connectors().ok()?;
        let index: i32 = self.extension.call("TextFocus", &(&connectors,)).ok()?;
        connectors.get(usize::try_from(index).ok()?).cloned()
    }

    fn can_scale(&self) -> bool {
        true
    }

    fn fractional_scale(&self) -> bool {
        self.fractional.load(Ordering::Relaxed)
    }

    fn can_make_primary(&self) -> bool {
        true
    }
}

/// The windows the extension listed, each on the connector its index names
/// among `connectors`.
pub fn windows_of(listed: Vec<Listed>, connectors: &[String]) -> Vec<Window> {
    listed
        .into_iter()
        .map(|(key, title, app, minimized, monitor)| Window {
            key,
            title,
            app,
            monitor: usize::try_from(monitor)
                .ok()
                .and_then(|i| connectors.get(i))
                .cloned(),
            minimized,
            elevated: false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_are_placed_on_the_connectors_their_indices_name() {
        let connectors = ["Meta-0".to_owned(), "Meta-1".to_owned()];
        let listed = vec![
            (7, "Term".into(), "Foot".into(), false, 1),
            (8, "Mail".into(), "".into(), true, -1),
            (9, "Odd".into(), "".into(), false, 5),
        ];
        let windows = windows_of(listed, &connectors);
        let places: Vec<_> = windows.iter().map(|w| w.monitor.as_deref()).collect();
        assert_eq!(places, [Some("Meta-1"), None, None]);
        assert!(windows[1].minimized);
    }
}
