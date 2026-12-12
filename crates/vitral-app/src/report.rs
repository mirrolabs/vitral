// SPDX-License-Identifier: AGPL-3.0-only
//! «Report a problem»: one plain-text file in the application's folder
//! ([`crate::config`]), `vitral-report-YYYYMMDD-HHMMSS.txt`, that says
//! which Vitral, on which system, what the application was doing
//! ([`state`]), and the end of the logs kept in that folder: each sender's
//! and receiver's (`vitral-windows.log`, `vitral-display.log`, … and the
//! logs of their two runs before, `.prev.log` and `.prev2.log`; the current
//! logs first, which take most of the report's [`BYTES`], their repeated
//! lines collapsed), the application's own record of how it
//! ended (`crash.log`), and on Windows the log of the sender's runs as an
//! administrator (`vitral-windows-admin.log`, in `%ProgramData%\Vitral`).
//! What could tell who or where the user is, is left out ([`redact`]). While sharing, the sender is first asked to mark what the
//! user saw (its command `seen`), and given [`SETTLE`] to write it in its
//! log. The file is then shown in the file manager, and the page of a new
//! issue ([`ISSUES_URL`]) opens in the browser, its description already
//! saying to attach the file, by name ([`issue`]); the window says the
//! same, until it is closed.

pub mod issue;
mod redact;
mod repeats;
pub mod state;

use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use redact::Redactor;

/// The page where a new issue is opened, for the report to be attached.
/// This is the only place to change it.
pub const ISSUES_URL: &str = "https://github.com/mirrolabs/vitral/issues/new";

/// How every link is secured (specification, section 3.1), recorded in
/// each report.
const LINK: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s, hybrid with ML-KEM-768 (spec 3.1)";

/// The most lines, and bytes, of the logs a report holds, in all.
const LINES: usize = 2000;
const BYTES: usize = 512 * 1024;

/// How long the sender is given to write in its log what the user saw.
pub const SETTLE: Duration = Duration::from_secs(1);

/// A report being written, away from the window's thread.
pub struct Writing {
    done: Receiver<io::Result<PathBuf>>,
}

impl Writing {
    /// Starts writing a report that says `state`, what the application
    /// does; after [`SETTLE`] where the sender was just asked to mark what
    /// the user saw (`marked`). `wake` redraws the window once it is
    /// written.
    pub fn start(
        state: Vec<(&'static str, String)>,
        marked: bool,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (send, done) = mpsc::channel();
        thread::spawn(move || {
            let written = finish(marked, thread::sleep, || save(&state));
            let _ = send.send(written);
            wake();
        });
        Self { done }
    }

    /// The file written, or why it could not be, once it is over.
    pub fn done(&self) -> Option<io::Result<PathBuf>> {
        match self.done.try_recv() {
            Ok(written) => Some(written),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(io::Error::other("no report written"))),
        }
    }
}

/// The last steps of a report, in order: where the sender `marked` what
/// the user saw, a `wait` of [`SETTLE`] for its log to say it; then the
/// report, `write`.
fn finish<R>(marked: bool, wait: impl FnOnce(Duration), write: impl FnOnce() -> R) -> R {
    if marked {
        wait(SETTLE);
    }
    write()
}

/// Writes a report that says `state`; returns its file.
fn save(state: &[(&'static str, String)]) -> io::Result<PathBuf> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let no_folder = || io::Error::other("the application has no folder");
    let file = crate::config::file(&file_name(now)).ok_or_else(no_folder)?;
    let folder = file.parent().ok_or_else(no_folder)?;
    std::fs::create_dir_all(folder)?;
    let mut about = vec![
        ("version", env!("CARGO_PKG_VERSION").to_owned()),
        ("written", format!("{} UTC", readable(now))),
        ("system", system()),
        ("link", LINK.to_owned()),
    ];
    about.extend(state.iter().cloned());
    let mut found = logs(folder);
    if let Some(admin) = admin_folder() {
        found.extend(logs(&admin));
    }
    let text = compose(&about, &found);
    std::fs::write(&file, Redactor::from_env().text(&text))?;
    Ok(file)
}

/// The folder of the log Windows' sender writes as an administrator,
/// `%ProgramData%\Vitral` (`vitral-windows-admin.log`); `None` elsewhere.
///
/// Those runs start apart from the application, which cannot read what they
/// say: installing the display driver and removing Vitral.
fn admin_folder() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let data = std::env::var_os("ProgramData").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(data).join("Vitral"))
}

/// The share of what a report holds that the current logs may take, in
/// quarters: the earlier runs' logs, which hold what came before a problem,
/// keep the rest, and take what the current logs leave.
const CURRENT_SHARE: usize = 3;

/// The report: what it is, `about` (one `name: value` a line), and the end
/// of each log, named: the current logs first, which hold what the user saw
/// last, so that a report cut short when pasted still has it, then those of
/// earlier runs.
fn compose(about: &[(&str, String)], logs: &[(String, String)]) -> String {
    let mut text = String::from(
        "Vitral problem report\n\
         Attach this file to the issue. Network addresses, keys, pairing codes, user\n\
         names and home folders are replaced by placeholders such as <ip-1>.\n\n",
    );
    for (name, value) in about {
        text.push_str(&format!("{name}: {value}\n"));
    }
    let earlier =
        |(name, _): &&(String, String)| GENERATIONS[..2].iter().any(|end| name.ends_with(end));
    let (before, current): (Vec<&(String, String)>, Vec<_>) = logs.iter().partition(earlier);
    let current: Vec<(String, String)> = current.into_iter().cloned().collect();
    let before: Vec<(String, String)> = before.into_iter().cloned().collect();
    let first = ends(
        &current,
        LINES / 4 * CURRENT_SHARE,
        BYTES / 4 * CURRENT_SHARE,
    );
    let lines: usize = first.iter().map(|end| end.lines().count()).sum();
    let bytes: usize = first.iter().map(|end| end.len()).sum();
    let then = ends(&before, LINES - lines, BYTES - bytes);
    let parts = current.iter().zip(first).chain(before.iter().zip(then));
    for ((name, _), end) in parts {
        let count = end.lines().count();
        text.push_str(&format!("\n--- {name}: the last {count} lines ---\n"));
        text.push_str(end);
        text.push('\n');
    }
    if logs.is_empty() {
        text.push_str("\n--- no log found ---\n");
    }
    text
}

/// The end of each of `logs`, `lines` lines and `bytes` bytes at most in
/// all, shared between them: what a short log leaves goes to the others.
fn ends(logs: &[(String, String)], lines: usize, bytes: usize) -> Vec<&str> {
    let mut order: Vec<&(String, String)> = logs.iter().collect();
    order.sort_by_key(|(_, text)| text.len());
    let (mut lines, mut bytes) = (lines, bytes);
    let mut cut = BTreeMap::new();
    for (done, (name, text)) in order.into_iter().enumerate() {
        let share = logs.len() - done;
        let end = tail(text, lines / share, bytes / share);
        lines = lines.saturating_sub(end.lines().count());
        bytes = bytes.saturating_sub(end.len());
        cut.insert(name.as_str(), end);
    }
    logs.iter()
        .map(|(name, _)| cut.get(name.as_str()).copied().unwrap_or_default())
        .collect()
}

/// The last `lines` whole lines of `text`, `bytes` bytes at most.
fn tail(text: &str, lines: usize, bytes: usize) -> &str {
    let body = text.trim_end_matches(['\n', '\r']);
    if lines == 0 {
        return "";
    }
    let mut start = 0;
    for (count, (at, _)) in body.rmatch_indices('\n').enumerate() {
        if count + 1 >= lines {
            start = at + 1;
            break;
        }
    }
    if body.len() - start > bytes {
        let least = body.len() - bytes;
        let boundary = (least..=body.len())
            .find(|&i| body.is_char_boundary(i))
            .unwrap_or(body.len());
        let at_line = body
            .get(..boundary)
            .is_none_or(|b| b.is_empty() || b.ends_with('\n'));
        let rest = body.get(boundary..).unwrap_or_default();
        start = if at_line {
            boundary
        } else {
            rest.find('\n').map_or(body.len(), |n| boundary + n + 1)
        };
    }
    body.get(start..).unwrap_or_default()
}

/// The generations of a rotated log, oldest first
/// ([`crate::session_log`]).
const GENERATIONS: [&str; 3] = [".prev2.log", ".prev.log", ".log"];

/// The logs in `folder`, each with its name, their repeated lines collapsed
/// ([`repeats`]): the current one of each rotated log, then the run before,
/// then the one before that.
fn logs(folder: &Path) -> Vec<(String, String)> {
    let mut found: BTreeMap<String, [Option<String>; 3]> = BTreeMap::new();
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((stem, part)) = GENERATIONS
            .iter()
            .enumerate()
            .find_map(|(part, end)| Some((name.strip_suffix(end)?.to_owned(), part)))
        else {
            continue;
        };
        if let Some(text) = read_end(&entry.path()) {
            found.entry(stem).or_default()[part] = Some(text);
        }
    }
    let mut logs = Vec::new();
    for part in (0..GENERATIONS.len()).rev() {
        for (stem, parts) in &found {
            if let Some(text) = &parts[part] {
                let name = format!("{stem}{}", GENERATIONS[part]);
                logs.push((name, repeats::collapse(text)));
            }
        }
    }
    logs
}

/// The end of the file `path`, [`BYTES`] at most, as text.
fn read_end(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok().filter(|m| m.is_file())?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(BYTES as u64)))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(BYTES as u64).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The name of the report written at `seconds` since 1970.
fn file_name(seconds: u64) -> String {
    let [year, month, day, hour, minute, second] = civil(seconds);
    format!("vitral-report-{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}.txt")
}

/// The date and time now, in UTC, as a report says it.
pub fn now_utc() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("{} UTC", readable(now))
}

/// `seconds` since 1970 as a date and a time, in UTC.
fn readable(seconds: u64) -> String {
    let [year, month, day, hour, minute, second] = civil(seconds);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// The year, month, day, hour, minute and second of `seconds` since 1970,
/// in UTC (the days to a civil date as in H. Hinnant's `civil_from_days`).
fn civil(seconds: u64) -> [u64; 6] {
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    let z = days + 719_468;
    let (era, day_of_era) = (z / 146_097, z % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    [year, month, day, time / 3_600, time % 3_600 / 60, time % 60]
}

/// The system: its kind and architecture, its name and version.
pub fn system() -> String {
    let mut parts = vec![format!(
        "{} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )];
    parts.extend(release());
    parts.join("; ")
}

/// Windows' name, version and build, as it keeps them.
#[cfg(windows)]
fn release() -> Vec<String> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let Ok(key) = key else {
        return Vec::new();
    };
    let text = |name: &str| key.get_value::<String, _>(name).ok();
    let build = text("CurrentBuildNumber").map(|build| match key.get_value::<u32, _>("UBR") {
        Ok(update) => format!("build {build}.{update}"),
        Err(_) => format!("build {build}"),
    });
    [text("ProductName"), text("DisplayVersion"), build]
        .into_iter()
        .flatten()
        .collect()
}

/// The distribution's name, and the kernel's version.
#[cfg(not(windows))]
fn release() -> Vec<String> {
    let read = |path: &str| std::fs::read_to_string(path).ok();
    let name = read("/etc/os-release").and_then(|t| pretty_name(&t));
    let kernel = read("/proc/sys/kernel/osrelease").map(|k| format!("kernel {}", k.trim()));
    [name, kernel].into_iter().flatten().collect()
}

/// The `PRETTY_NAME` of an `os-release` file.
#[cfg_attr(windows, allow(dead_code))]
fn pretty_name(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim().trim_matches(['"', '\'']).to_owned())
        .filter(|v| !v.is_empty())
}

/// Shows `file` in the file manager: selected, on Windows; its folder,
/// elsewhere.
pub fn show(file: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // As Explorer reads it: `/select,"C:\…\file"`, the path in quotes,
        // as it may hold spaces.
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", file.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    if let Some(folder) = file.parent() {
        if let Ok(mut child) = std::process::Command::new("xdg-open").arg(folder).spawn() {
            // Waited for, so that it leaves nothing behind once it ends.
            thread::spawn(move || child.wait());
        }
    }
}

#[cfg(test)]
mod tests;
