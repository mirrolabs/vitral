// SPDX-License-Identifier: AGPL-3.0-only
//! The log of what this program does as an administrator (`--install-driver`,
//! `--allow-network`, `--uninstall`): `vitral-windows-admin.log` in
//! `%ProgramData%\Vitral`, which the application's problem report gathers.
//!
//! Windows starts these runs with the user's permission, apart from the
//! application, which cannot read their standard output or error. Each line
//! goes to standard error too, as `say!` writes it. The log is kept in two
//! files: a run that finds it past [`ROTATE_AT`] renames it
//! `vitral-windows-admin.prev.log`, replacing the one before, and starts
//! it again.
//! Users may make folders in `%ProgramData%` too, so the log is written only
//! in a folder that administrators own:
//!
//! 1. A missing folder is made owned by Administrators, with an access list
//!    of its own that lets users only read
//!    (`vitral_win32::admin_folder::create`).
//! 2. The folder is opened itself, never a link it may be, and held open
//!    without sharing deletion, so that it cannot be renamed or replaced
//!    while the log is opened in it.
//! 3. A folder that is a link, or that the Administrators group or SYSTEM
//!    does not own, gets no log; nor does a log file that is a link.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// The log's file name, in `%ProgramData%\Vitral`; `vitral-app`'s report
/// reads the same folder.
const NAME: &str = "vitral-windows-admin.log";

/// Bytes past which the log starts again, its end kept as the run before.
const ROTATE_AT: u64 = 1024 * 1024;

/// The command-line options that run as an administrator.
const JOBS: [&str; 3] = ["--install-driver", "--allow-network", "--uninstall"];

/// The open log, while this run is an administrator's job.
static LOG: OnceLock<Mutex<File>> = OnceLock::new();

/// The administrator's job named in `args`, if any.
fn job(args: &[String]) -> Option<&'static str> {
    JOBS.into_iter()
        .find(|job| args.iter().any(|arg| arg == job))
}

/// Opens the log if this run is an administrator's job, and says that it
/// started; returns the job.
pub fn start() -> Option<&'static str> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let job = job(&args)?;
    if let Some(file) = folder().and_then(|dir| open(&dir)) {
        let _ = LOG.set(Mutex::new(file));
    }
    append(&format!(
        "{job} started, version {}",
        env!("CARGO_PKG_VERSION")
    ));
    Some(job)
}

/// Writes `line` to standard error and, in an administrator's job, to the log.
pub fn say(line: &str) {
    say!("{line}");
    append(line);
}

/// Writes `line` to the log alone, in an administrator's job.
pub fn append(line: &str) {
    let Some(log) = LOG.get() else {
        return;
    };
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Ok(mut file) = log.lock() {
        let _ = writeln!(file, "[{seconds}] {line}");
    }
}

/// `%ProgramData%\Vitral`.
fn folder() -> Option<PathBuf> {
    let data = std::env::var_os("ProgramData").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(data).join("Vitral"))
}

/// True if `path` exists as a link of any kind, which is not followed.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The folder `dir`, made where missing and held open while the log is
/// opened in it; `None` where it is a link, or not owned by Administrators
/// or SYSTEM.
#[cfg(windows)]
fn hold(dir: &Path) -> Option<File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    /// Rights to read the folder's owner and attributes.
    const READ_CONTROL: u32 = 0x0002_0000;
    const FILE_READ_ATTRIBUTES: u32 = 0x0080;
    /// Shared for reading and writing, not deletion: no one may rename or
    /// remove the folder while it is held.
    const FILE_SHARE_READ: u32 = 0x0001;
    const FILE_SHARE_WRITE: u32 = 0x0002;
    /// Opens a folder, and a reparse point itself rather than what it names.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0010;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    // An existing folder, or anything else of that name, is checked below.
    let _ = vitral_win32::admin_folder::create(dir);
    let folder = OpenOptions::new()
        .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir)
        .ok()?;
    let attributes = folder.metadata().ok()?.file_attributes();
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 || attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return None;
    }
    vitral_win32::admin_folder::owned_by_administrators(&folder)
        .ok()?
        .then_some(folder)
}

/// The folder `dir`, made where missing and held open; `None` where it is a
/// link. Only the tests run here.
#[cfg(not(windows))]
fn hold(dir: &Path) -> Option<File> {
    if is_link(dir) {
        return None;
    }
    fs::create_dir_all(dir).ok()?;
    if is_link(dir) {
        return None;
    }
    File::open(dir).ok()
}

/// Opens the log in `dir` to add to it, after starting it again if it grew
/// past [`ROTATE_AT`]; `None` where `dir` cannot be [held](hold) or the log
/// is a link.
fn open(dir: &Path) -> Option<File> {
    let _folder = hold(dir)?;
    let path = dir.join(NAME);
    if is_link(&path) {
        return None;
    }
    if fs::metadata(&path).is_ok_and(|m| m.len() > ROTATE_AT) {
        let _ = fs::rename(&path, dir.join("vitral-windows-admin.prev.log"));
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        /// Opens a reparse point itself rather than what it names.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(&path).ok()?;
    file.metadata().ok().filter(|m| m.is_file())?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_administrators_jobs_are_logged() {
        let args = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(job(&args(&["--uninstall"])), Some("--uninstall"));
        assert_eq!(job(&args(&["--install-driver"])), Some("--install-driver"));
        assert_eq!(job(&args(&["--allow-network"])), Some("--allow-network"));
        assert_eq!(job(&args(&["--extend", "--web", "0.0.0.0:7421"])), None);
    }

    #[test]
    fn the_log_is_added_to_and_starts_again_when_large() {
        let dir = std::env::temp_dir().join(format!("vitral-admin-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        writeln!(open(&dir).unwrap(), "one").unwrap();
        writeln!(open(&dir).unwrap(), "two").unwrap();
        assert_eq!(fs::read_to_string(dir.join(NAME)).unwrap(), "one\ntwo\n");
        fs::write(dir.join(NAME), vec![b'x'; ROTATE_AT as usize + 1]).unwrap();
        writeln!(open(&dir).unwrap(), "three").unwrap();
        assert_eq!(fs::read_to_string(dir.join(NAME)).unwrap(), "three\n");
        assert!(dir.join("vitral-windows-admin.prev.log").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_log_that_is_a_link_is_not_followed() {
        let dir = std::env::temp_dir().join(format!("vitral-admin-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("elsewhere");
        fs::write(&target, "kept\n").unwrap();
        std::os::unix::fs::symlink(&target, dir.join(NAME)).unwrap();
        assert!(open(&dir).is_none());
        let linked = dir.join("linked");
        std::os::unix::fs::symlink(&dir, &linked).unwrap();
        assert!(open(&linked).is_none());
        assert_eq!(fs::read_to_string(&target).unwrap(), "kept\n");
        let _ = fs::remove_dir_all(&dir);
    }
}
