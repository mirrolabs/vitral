// SPDX-License-Identifier: AGPL-3.0-only
//! KWin 6.0 to 6.7 let a program record the screen
//! (`zkde_screencast_unstable_v1`) and give input (`org_kde_kwin_fake_input`)
//! only if an application's `.desktop` file names that program's executable
//! in `Exec` and lists those interfaces in `X-KDE-Wayland-Interfaces`; KWin
//! 6.8 asks it only of sandboxed programs. This program writes its own, for
//! where it runs from, in the user's applications folder, before it
//! connects to KWin, and has KDE read its applications again
//! (`kbuildsycoca6`), so that a copy unpacked anywhere works without an
//! installer. KWin reads the file for each new connection.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use super::Result;

/// The file's name, in the user's applications folder.
pub const FILE: &str = "com.mirrolabs.vitral-display.desktop";
/// The interfaces KWin restricts that this program uses.
const INTERFACES: &str = "zkde_screencast_unstable_v1,org_kde_kwin_fake_input";

/// Makes sure KWin lets this program record and give input; true if the
/// file was written now.
pub fn ensure() -> Result<bool> {
    let exe = fs::canonicalize(env::current_exe()?)?;
    let path = applications()?.join(FILE);
    let wanted = desktop_file(&exe).ok_or(
        "this program's folder has a control character in its name, which KDE's permission file cannot hold",
    )?;
    if fs::read_to_string(&path).is_ok_and(|now| now == wanted) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&path, wanted)?;
    // KDE reads the applications folder into its cache, where KWin looks.
    let _ = Command::new("kbuildsycoca6").output();
    Ok(true)
}

/// The user's applications folder.
fn applications() -> Result<PathBuf> {
    let data = env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or("no home folder for KDE's permission file")?;
    Ok(data.join("applications"))
}

/// The `.desktop` file for the executable at `exe`: its path quoted, as the
/// Desktop Entry Specification says of `Exec`, where it holds a space or a
/// character the specification reserves. `None` for a path with a control
/// character, such as a line end, which would end `Exec` and add lines of
/// its own to the file.
fn desktop_file(exe: &Path) -> Option<String> {
    let path = exe.display().to_string();
    if path.chars().any(char::is_control) {
        return None;
    }
    let reserved = |c: char| " \t\n\"'\\><~|&;$*?#()`".contains(c);
    let exec = if path.contains(reserved) {
        let escaped: String = path
            .chars()
            .flat_map(|c| match c {
                '"' | '`' | '$' | '\\' => vec!['\\', c],
                _ => vec![c],
            })
            .collect();
        format!("\"{escaped}\"")
    } else {
        path
    };
    Some(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Vitral display\n\
         Comment=Turns devices into monitors of this desktop\n\
         Exec={exec}\n\
         NoDisplay=true\n\
         X-KDE-Wayland-Interfaces={INTERFACES}\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_names_this_program_and_the_interfaces_it_uses() {
        let file = desktop_file(Path::new("/opt/vitral/vitral-display")).unwrap();
        assert!(file.starts_with("[Desktop Entry]\n"));
        assert!(file.contains("\nExec=/opt/vitral/vitral-display\n"));
        assert!(file.contains(
            "\nX-KDE-Wayland-Interfaces=zkde_screencast_unstable_v1,org_kde_kwin_fake_input\n"
        ));
        assert!(file.contains("\nNoDisplay=true\n"));
    }

    #[test]
    fn a_path_with_spaces_is_quoted() {
        let file = desktop_file(Path::new("/home/a b/Vitral $1/vitral-display")).unwrap();
        assert!(file.contains("\nExec=\"/home/a b/Vitral \\$1/vitral-display\"\n"));
    }

    #[test]
    fn a_path_with_a_line_end_adds_no_line() {
        let folder = "/tmp/x\nX-KDE-Wayland-Interfaces=other\n/vitral-display";
        assert_eq!(desktop_file(Path::new(folder)), None);
    }
}
