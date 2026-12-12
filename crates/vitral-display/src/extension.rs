// SPDX-License-Identifier: AGPL-3.0-only
//! Installs Vitral's GNOME Shell extension for this user: it tells the
//! sender where the windows are, so that a device copies a moved window
//! instead of receiving it again (`docs/window-moves-gnome.md`).
//!
//! The extension is read-only; it goes into the user's own extensions
//! folder, with no root, and is added to the extensions GNOME enables. GNOME
//! on Wayland finds a new extension, or runs a new version of it, when the
//! user next logs in. Two ways in:
//!
//! 1. `--install-gnome-extension`, typed by the user: writes it, and enables
//!    it even where the user had turned it off.
//! 2. `--update-gnome-extension`, run by Vitral's application at start:
//!    writes it only where the copy installed is missing, older, or differs
//!    at the same version ([`need`]), enables it unless the user turned it or every extension
//!    off, and says in one line what it did and whether GNOME runs it
//!    ([`log_lines::gnome_extension`]).
//!
//! The extension answers only the executables listed in a file of Vitral's
//! configuration folder ([`callers`]); both ways in add this program to it,
//! as does every start of the sender on GNOME.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use vitral_sender::gnome::windows::{EXTENSION, NAME};
use vitral_sender::Result;
use vitral_transport::log_lines::{self, ExtensionDone};

/// The extension's description; its `version` is raised with every change
/// of the extension, so that the application updates older copies.
const METADATA: &str =
    include_str!("../gnome-extension/vitral-windows@mirrolabs.com/metadata.json");
const SCRIPT: &str = include_str!("../gnome-extension/vitral-windows@mirrolabs.com/extension.js");

/// GNOME's settings of extensions, in `org.gnome.shell`.
const ENABLED: &str = "enabled-extensions";
const DISABLED: &str = "disabled-extensions";
const ALL_OFF: &str = "disable-user-extensions";

pub use callers::allow;

/// What the copy of the extension installed needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// None is installed.
    Install,
    /// The copy installed is older, or differs at the same version.
    Update,
    /// The copy installed is this one, or newer.
    Nothing,
}

/// Writes the extension into the user's extensions folder and enables it,
/// as the user asked.
pub fn install() -> Result<()> {
    let dir = folder()?;
    write(&dir)?;
    allow();
    println!(
        "vitral-display: the extension {EXTENSION} is in {}",
        dir.display()
    );
    // Asked for by name: on again, if the user had turned it off.
    let disabled = gsettings(&["get", "org.gnome.shell", DISABLED])?;
    if let Some(list) = without_extension(&disabled) {
        gsettings(&["set", "org.gnome.shell", DISABLED, &list])?;
    }
    enable()?;
    if gsettings(&["get", "org.gnome.shell", ALL_OFF])?.trim() == "true" {
        println!(
            "vitral-display: GNOME has extensions turned off; turn them on in the \
             Extensions application for this one to run"
        );
    }
    println!(
        "vitral-display: the extension is enabled; GNOME loads it once you log out and \
         back in (or at once, if it already knew it). \
         `gnome-extensions uninstall {EXTENSION}` removes it"
    );
    Ok(())
}

/// Installs or updates the extension where the copy installed is missing,
/// older or different ([`need`]), then says in one line what was done and whether GNOME runs it.
///
/// A copy written is enabled unless the user turned it off
/// (`disabled-extensions`), turned every extension off, or runs a GNOME
/// Shell the extension does not list; a copy left as it was keeps its
/// settings, and is said to be current only where it is enabled.
pub fn update() -> Result<()> {
    allow();
    let dir = folder()?;
    let installed = |name: &str| fs::read_to_string(dir.join(name)).ok();
    let need = need(
        installed("metadata.json").as_deref(),
        installed("extension.js").as_deref(),
    );
    if need != Need::Nothing {
        write(&dir)?;
    }
    let on = match (need, supported(shell_version().as_deref())) {
        (_, false) => Ok(false),
        (Need::Nothing, true) => enabled(),
        (Need::Install | Need::Update, true) => enable_unless_off(),
    };
    let done = match on {
        Ok(true) => match need {
            Need::Install => ExtensionDone::Installed,
            Need::Update => ExtensionDone::Updated,
            Need::Nothing => ExtensionDone::Current,
        },
        Ok(false) => ExtensionDone::NotEnabled,
        Err(e) => {
            eprintln!("vitral-display: the extension is not enabled: {e}");
            ExtensionDone::NotEnabled
        }
    };
    println!(
        "vitral-display: {}",
        log_lines::gnome_extension(done, running())
    );
    Ok(())
}

/// True if GNOME will run the extension once the user logs in again: the
/// copy installed is this one, or newer, it is enabled, and the GNOME Shell
/// installed is one it runs on. Asked where GNOME does not list windows
/// through it now, to tell devices why ([`vitral_sender::bring::Desk`]).
pub fn after_login() -> bool {
    let Ok(dir) = folder() else {
        return false;
    };
    let installed = |name: &str| fs::read_to_string(dir.join(name)).ok();
    let current = need(
        installed("metadata.json").as_deref(),
        installed("extension.js").as_deref(),
    ) == Need::Nothing;
    current && enabled().unwrap_or(false) && supported(shell_version().as_deref())
}

/// The extension's folder in the user's extensions.
fn folder() -> Result<PathBuf> {
    let data = match env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?).join(".local/share"),
    };
    Ok(data.join("gnome-shell/extensions").join(EXTENSION))
}

/// Writes the extension's two files into `dir`.
fn write(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("metadata.json"), METADATA)?;
    fs::write(dir.join("extension.js"), SCRIPT)?;
    Ok(())
}

/// Adds the extension to those GNOME enables, unless it is there.
fn enable() -> Result<()> {
    let enabled = gsettings(&["get", "org.gnome.shell", ENABLED])?;
    match with_extension(&enabled) {
        Some(list) => {
            gsettings(&["set", "org.gnome.shell", ENABLED, &list])?;
        }
        None if listed(&enabled) => {}
        None => return Err(format!("GNOME's enabled extensions are unreadable: {enabled}").into()),
    }
    Ok(())
}

/// True if the user turned the extension off, or every extension.
fn turned_off() -> Result<bool> {
    Ok(
        gsettings(&["get", "org.gnome.shell", ALL_OFF])?.trim() == "true"
            || listed(&gsettings(&["get", "org.gnome.shell", DISABLED])?),
    )
}

/// Enables the extension unless the user turned it off, or turned every
/// extension off; true if it is enabled.
fn enable_unless_off() -> Result<bool> {
    if turned_off()? {
        return Ok(false);
    }
    enable()?;
    Ok(true)
}

/// True if GNOME enables the extension: listed among the enabled ones, and
/// not turned off.
fn enabled() -> Result<bool> {
    Ok(!turned_off()? && listed(&gsettings(&["get", "org.gnome.shell", ENABLED])?))
}

/// The major version of the GNOME Shell installed, as `gnome-shell
/// --version` says it ("GNOME Shell 46.0"); `None` where it does not say.
fn shell_version() -> Option<String> {
    let out = Command::new("gnome-shell").arg("--version").output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout);
    let version = said.trim().rsplit(' ').next()?;
    let major = version.split('.').next()?;
    (!major.is_empty() && major.chars().all(|c| c.is_ascii_digit())).then(|| major.to_owned())
}

/// True if the extension runs on GNOME Shell `major`: its `shell-version`
/// lists it. An unknown version is taken to be one it runs on.
fn supported(major: Option<&str>) -> bool {
    let Some(major) = major else {
        return true;
    };
    serde_json::from_str::<serde_json::Value>(METADATA)
        .ok()
        .and_then(|m| m.get("shell-version")?.as_array().cloned())
        .is_some_and(|listed| listed.iter().any(|v| v.as_str() == Some(major)))
}

/// True if GNOME Shell runs the extension now: its bus name has an owner.
fn running() -> bool {
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return false;
    };
    let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(&connection) else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from(NAME) else {
        return false;
    };
    bus.name_has_owner(name).unwrap_or(false)
}

/// What the copy installed needs, from its `metadata.json` and
/// `extension.js` (`None` where a file is missing or unreadable).
///
/// A copy whose `metadata.json` has no `version` is older than any that
/// has one. A newer copy, which a newer Vitral wrote, is left as it is.
fn need(metadata: Option<&str>, script: Option<&str>) -> Need {
    let Some(metadata) = metadata else {
        return Need::Install;
    };
    let installed = version(metadata).unwrap_or(0);
    let ours = version(METADATA).unwrap_or(0);
    if installed > ours {
        Need::Nothing
    } else if installed < ours || metadata != METADATA || script != Some(SCRIPT) {
        Need::Update
    } else {
        Need::Nothing
    }
}

/// The `version` of a `metadata.json`.
fn version(metadata: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(metadata)
        .ok()?
        .get("version")?
        .as_u64()
}

/// What `gsettings` says to `args`.
fn gsettings(args: &[&str]) -> Result<String> {
    let out = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|e| format!("gsettings did not run ({e}); is this a GNOME session?"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("gsettings {}: {}", args.join(" "), said.trim()).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The quoted items of a list of strings as `gsettings get` prints it;
/// `None` if `list` is not one.
fn items(list: &str) -> Option<Vec<&str>> {
    let list = list.trim().trim_start_matches("@as").trim();
    let inner = list.strip_prefix('[')?.strip_suffix(']')?.trim();
    Some(if inner.is_empty() {
        Vec::new()
    } else {
        inner.split(',').map(str::trim).collect()
    })
}

/// True if the list of strings `list` holds this extension.
fn listed(list: &str) -> bool {
    let quoted = format!("'{EXTENSION}'");
    items(list).is_some_and(|items| items.contains(&quoted.as_str()))
}

/// The list of enabled extensions `current` (as `gsettings get` prints a
/// list of strings) with this extension added; `None` if it is already in
/// it, or `current` is not a list.
fn with_extension(current: &str) -> Option<String> {
    let mut items = items(current)?;
    let quoted = format!("'{EXTENSION}'");
    if items.contains(&quoted.as_str()) {
        return None;
    }
    items.push(&quoted);
    Some(format!("[{}]", items.join(", ")))
}

/// The list of strings `current` without this extension; `None` if it is
/// not in it, or `current` is not a list.
fn without_extension(current: &str) -> Option<String> {
    let items = items(current)?;
    let quoted = format!("'{EXTENSION}'");
    if !items.contains(&quoted.as_str()) {
        return None;
    }
    let kept: Vec<&str> = items.into_iter().filter(|i| *i != quoted).collect();
    Some(format!("[{}]", kept.join(", ")))
}

mod callers;
#[cfg(test)]
mod tests;
