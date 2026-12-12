// SPDX-License-Identifier: AGPL-3.0-only
//! The programs Vitral's GNOME Shell extension answers: the file
//! `~/.config/vitral/gnome-extension-callers` (under `$XDG_CONFIG_HOME` where
//! set), one executable's absolute path per line, the most recent first.
//!
//! The extension refuses any D-Bus caller whose process does not run one of
//! the executables listed, as `/proc/<pid>/exe` names it. Vitral may be
//! unpacked anywhere and moved, and GNOME Shell loads a new version of an
//! extension only at the next login, so the list is kept outside the
//! extension: this program adds its own path each time it starts on GNOME or
//! installs the extension ([`allow`]), and the extension reads the file again
//! when it changes.

use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use vitral_sender::Result;

/// The file's name in Vitral's configuration folder; the extension reads
/// the same path.
const FILE: &str = "gnome-extension-callers";
/// How many executables the file lists: several copies of Vitral may be
/// installed, and each adds itself when it starts.
const KEPT: usize = 4;

/// Adds this program's executable to those the extension answers, and says
/// on the standard error where that fails.
pub fn allow() {
    if let Err(e) = add_this_program() {
        eprintln!("vitral-display: the GNOME Shell extension will not answer this program: {e}");
    }
}

/// Adds this program's executable to the file, rewritten whole.
fn add_this_program() -> Result<()> {
    let file = file().ok_or("neither XDG_CONFIG_HOME nor HOME is set")?;
    let exe = env::current_exe()?;
    let exe = exe.to_str().ok_or("its path is not UTF-8")?;
    let current = fs::read_to_string(&file).unwrap_or_default();
    let text =
        with(&current, exe, |path| Path::new(path).is_file()).ok_or("its path cannot be listed")?;
    if text != current {
        write(&file, &text)?;
    }
    Ok(())
}

/// The file in Vitral's configuration folder.
fn file() -> Option<PathBuf> {
    let env = |name: &str| env::var_os(name).filter(|v| !v.is_empty());
    env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join("vitral").join(FILE))
}

/// The file's text `current` with `exe` first, followed by the other paths
/// listed that still `exist`, at most [`KEPT`] in all.
///
/// Returns `None` where `exe` cannot be a line of the file: a relative path,
/// or one with a control character.
fn with(current: &str, exe: &str, exist: impl Fn(&str) -> bool) -> Option<String> {
    if !exe.starts_with('/') || exe.chars().any(char::is_control) {
        return None;
    }
    let others = current
        .lines()
        .filter(|line| line.starts_with('/') && *line != exe && exist(line));
    let kept: Vec<&str> = std::iter::once(exe).chain(others).take(KEPT).collect();
    Some(kept.iter().map(|line| format!("{line}\n")).collect())
}

/// Writes `text` to `file` through a file beside it, renamed into place, so
/// that the extension never reads half of it; the folder is made private
/// where it is missing.
fn write(file: &Path, text: &str) -> Result<()> {
    let dir = file.parent().ok_or("the file has no folder")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let partial = dir.join(format!(".{FILE}.{}", std::process::id()));
    let written = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&partial)
        .and_then(|mut f| f.write_all(text.as_bytes()));
    if let Err(e) = written.and_then(|()| fs::rename(&partial, file)) {
        let _ = fs::remove_file(&partial);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_program_is_listed_first_and_the_list_stays_short() {
        let all = |_: &str| true;
        assert_eq!(
            with("", "/opt/vitral/vitral-display", all).as_deref(),
            Some("/opt/vitral/vitral-display\n")
        );
        // Listed already: moved to the front, once.
        let current = "/a/vitral-display\n/b/vitral-display\n";
        assert_eq!(
            with(current, "/b/vitral-display", all).as_deref(),
            Some("/b/vitral-display\n/a/vitral-display\n")
        );
        // At most KEPT, the oldest dropped.
        let current = "/1\n/2\n/3\n/4\n";
        assert_eq!(
            with(current, "/5", all).as_deref(),
            Some("/5\n/1\n/2\n/3\n")
        );
    }

    #[test]
    fn paths_gone_and_lines_that_are_no_paths_are_dropped() {
        let current = "/gone/vitral-display\nrelative\n\n/kept/vitral-display\n";
        let exist = |path: &str| !path.starts_with("/gone");
        assert_eq!(
            with(current, "/new/vitral-display", exist).as_deref(),
            Some("/new/vitral-display\n/kept/vitral-display\n")
        );
    }

    #[test]
    fn a_path_that_cannot_be_one_line_is_not_listed() {
        let all = |_: &str| true;
        assert_eq!(with("", "vitral-display", all), None);
        assert_eq!(with("", "/a\n/b/vitral-display", all), None);
        assert_eq!(with("", "/a\r/vitral-display", all), None);
    }

    #[test]
    fn the_file_is_replaced_whole_in_a_private_folder() {
        use std::os::unix::fs::PermissionsExt;
        let base = env::temp_dir().join(format!("vitral-callers-test-{}", std::process::id()));
        let file = base.join("vitral").join(FILE);
        write(&file, "/a\n").unwrap();
        write(&file, "/b\n/a\n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "/b\n/a\n");
        let mode = fs::metadata(base.join("vitral"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
        let names: Vec<_> = fs::read_dir(base.join("vitral")).unwrap().collect();
        assert_eq!(names.len(), 1, "no partial file is left");
        fs::remove_dir_all(&base).unwrap();
    }
}
