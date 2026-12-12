// SPDX-License-Identifier: AGPL-3.0-only
//! Vitral's entry in the applications menu of a Linux desktop, which gives
//! the window Vitral's icon in the dock, Alt+Tab and the overview.
//!
//! On Wayland, GNOME and KDE Plasma take a window's icon from the `.desktop`
//! file named after the window's app id ([`crate::APP_ID`]), or whose
//! `StartupWMClass` names it; without one they show a generic icon.
//! `install.sh` writes that file. A copy run from its unpacked folder writes
//! it for the user, in the background, at start:
//!
//! 1. the icon, drawn at [`SIZES`], in
//!    `~/.local/share/icons/hicolor/<size>x<size>/apps/sh.vitral.Vitral.png`;
//! 2. `~/.local/share/applications/sh.vitral.Vitral.desktop`, whose `Exec`
//!    and `TryExec` name the running program, so that the entry hides itself
//!    once the folder is deleted.
//!
//! An entry the application did not write, such as `install.sh`'s, is kept
//! while its program exists: only the icon is written. A system-wide entry,
//! such as a distribution package's, leaves nothing to write. The work is
//! done once per version of Vitral and path of the program, and again where
//! the entry or the icon was deleted: the file `desktop-entry`
//! ([`crate::config`]) remembers the version and the path.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;

const STATE: &str = "desktop-entry";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The sizes, in pixels, the icon is written at: from the menu's smallest
/// to the overview's on a screen scaled twice.
const SIZES: [usize; 6] = [32, 48, 64, 128, 256, 512];

/// The key that marks an entry the application wrote, which it may rewrite
/// for another program path.
const MARK: &str = "X-Vitral-Written-By-App";

/// What is written at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// A system-wide entry gives the window its icon.
    Nothing,
    /// The user's entry is kept: only the icon is written.
    Icon,
    /// The icon and the entry, for the running program.
    Entry,
}

/// What is remembered: the version and the program path last kept.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Remembered {
    version: Option<String>,
    program: Option<String>,
}

/// Writes the entry and the icon in a thread of their own, unless this
/// version and program path already did and both are still there.
pub fn keep() {
    let _ = thread::Builder::new()
        .name("desktop-entry".into())
        .spawn(|| {
            let (Some(program), Some(home)) = (running_program(), data_home()) else {
                return;
            };
            if !due(&load(), VERSION, &program) && present(&home) {
                return;
            }
            if write(&home, &data_dirs(), &program).is_ok() {
                save(&Remembered {
                    version: Some(VERSION.to_owned()),
                    program: Some(program),
                });
            }
        });
}

/// The running program's path, if it is UTF-8 as a `.desktop` file is.
fn running_program() -> Option<String> {
    std::env::current_exe().ok()?.to_str().map(str::to_owned)
}

/// True if the entry is to be checked: for a new version or program path.
fn due(remembered: &Remembered, version: &str, program: &str) -> bool {
    remembered.version.as_deref() != Some(version) || remembered.program.as_deref() != Some(program)
}

/// True if the user's data folder `home` has the entry and the icon, which
/// `install.sh --uninstall` or the user may have deleted since.
fn present(home: &Path) -> bool {
    home.join("applications").join(desktop_file()).is_file() && icon_file(home, 64).is_file()
}

/// The entry's file name, `sh.vitral.Vitral.desktop`.
fn desktop_file() -> String {
    format!("{}.desktop", crate::APP_ID)
}

/// The icon's file at `side` pixels in the user's data folder `home`.
fn icon_file(home: &Path, side: usize) -> PathBuf {
    home.join("icons/hicolor")
        .join(format!("{side}x{side}/apps"))
        .join(format!("{}.png", crate::APP_ID))
}

/// What to write, given the user's entry (`user`), whether a system-wide
/// entry exists (`system`), the running program and whether a path names an
/// existing file (`exists`).
///
/// 1. Without a user entry, a system-wide one serves; otherwise the entry
///    is written.
/// 2. An entry the application wrote is written again, for this program.
/// 3. Another entry is kept while its program exists, and replaced once its
///    program is gone or it names none.
fn plan(user: Option<&str>, system: bool, program: &str, exists: impl Fn(&str) -> bool) -> Plan {
    let Some(user) = user else {
        return if system { Plan::Nothing } else { Plan::Entry };
    };
    if field(user, MARK) == Some("true") {
        return Plan::Entry;
    }
    match exec_program(user) {
        Some(named) if named == program || exists(&named) => Plan::Icon,
        _ => Plan::Entry,
    }
}

/// The `.desktop` file for `program`; `None` for a path with a control
/// character, which a desktop entry cannot hold.
fn entry(program: &str) -> Option<String> {
    let exec = exec_value(program)?;
    let try_exec = program.replace('\\', "\\\\");
    let id = crate::APP_ID;
    Some(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Vitral\n\
         Comment=Use a phone or tablet as another screen\n\
         Keywords=screen;display;monitor;tablet;phone;\n\
         Exec={exec}\n\
         TryExec={try_exec}\n\
         Icon={id}\n\
         StartupWMClass={id}\n\
         Terminal=false\n\
         Categories=Utility;\n\
         {MARK}=true\n"
    ))
}

/// `program` as the `Exec` key's value: one quoted argument.
///
/// Inside the quotes, `"`, `` ` ``, `$` and `\` take a backslash, `%` is
/// doubled, and then every backslash is doubled, as the key's string type
/// escapes it (Desktop Entry Specification, "The Exec key").
fn exec_value(program: &str) -> Option<String> {
    if program.chars().any(char::is_control) {
        return None;
    }
    let mut arg = String::from('"');
    for c in program.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            arg.push('\\');
        }
        arg.push(c);
    }
    arg.push('"');
    Some(arg.replace('%', "%%").replace('\\', "\\\\"))
}

/// The program the entry's `Exec` key runs: its first argument, unquoted.
fn exec_program(entry: &str) -> Option<String> {
    let value = unescape(field(entry, "Exec")?);
    let mut chars = value.trim_start().chars();
    let mut program = String::new();
    if value.trim_start().starts_with('"') {
        chars.next();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => program.push(chars.next()?),
                c => program.push(c),
            }
        }
    } else {
        program.extend(chars.take_while(|c| !c.is_whitespace()));
    }
    let program = program.replace("%%", "%");
    (!program.is_empty()).then_some(program)
}

/// The value of `key` in the entry's `[Desktop Entry]` group.
fn field<'a>(entry: &'a str, key: &str) -> Option<&'a str> {
    let mut in_group = false;
    for line in entry.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
        } else if let Some((name, value)) = line.split_once('=') {
            if in_group && name.trim() == key {
                return Some(value.trim());
            }
        }
    }
    None
}

/// A string value with its escapes `\s`, `\n`, `\t`, `\r` and `\\` undone.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// True for the entry an earlier `install.sh` wrote, `vitral.desktop`,
/// which ran the copy in `<data home>/vitral` (`installed`).
fn earlier_install(entry: &str, installed: &Path) -> bool {
    field(entry, "Name") == Some("Vitral")
        && exec_program(entry).is_some_and(|p| Path::new(&p) == installed)
}

/// Writes what [`plan`] says for `program` in the user's data folder
/// `home`, given the system's data folders `dirs`.
fn write(home: &Path, dirs: &[PathBuf], program: &str) -> io::Result<()> {
    let apps = home.join("applications");
    let file = apps.join(desktop_file());
    // The menu would list Vitral twice beside an earlier `install.sh`'s.
    let earlier = apps.join("vitral.desktop");
    if fs::read_to_string(&earlier)
        .is_ok_and(|text| earlier_install(&text, &home.join("vitral").join("vitral")))
    {
        let _ = fs::remove_file(&earlier);
    }
    let user = fs::read_to_string(&file).ok();
    let system = dirs
        .iter()
        .any(|d| d.join("applications").join(desktop_file()).is_file());
    match plan(user.as_deref(), system, program, |p| Path::new(p).is_file()) {
        Plan::Nothing => Ok(()),
        Plan::Icon => write_icon(home),
        Plan::Entry => {
            let Some(text) = entry(program) else {
                return Ok(());
            };
            // The icon first, so that the desktop finds it with the entry.
            write_icon(home)?;
            put(&file, text.as_bytes())
        }
    }
}

/// Writes the icon at every size of [`SIZES`] into the user's hicolor theme.
fn write_icon(home: &Path) -> io::Result<()> {
    for side in SIZES {
        put(&icon_file(home, side), &png(side)?)?;
    }
    let theme = home.join("icons/hicolor");
    // GTK reads a theme's folders again once the theme's own time changes.
    if let Ok(dir) = fs::File::open(&theme) {
        let _ = dir.set_modified(std::time::SystemTime::now());
    }
    Ok(())
}

/// The icon, `side` pixels square, as a PNG file.
fn png(side: usize) -> io::Result<Vec<u8>> {
    let icon = crate::icon_of_side(side);
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, icon.width, icon.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(io::Error::other)?;
    writer
        .write_image_data(&icon.rgba)
        .map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)?;
    Ok(out)
}

/// Writes `bytes` to `file` through a hidden file beside it, so that the
/// desktop never reads half a file.
fn put(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = file.parent().ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(dir)?;
    let name = file.file_name().ok_or(io::ErrorKind::NotFound)?;
    let temporary = dir.join(format!(".{}.new", name.to_string_lossy()));
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, file)
}

/// `$XDG_DATA_HOME`, or `~/.local/share`.
fn data_home() -> Option<PathBuf> {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    env("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// `$XDG_DATA_DIRS`, or `/usr/local/share` and `/usr/share`.
fn data_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    dirs.split(':')
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .collect()
}

fn load() -> Remembered {
    crate::config::file(STATE)
        .and_then(|f| crate::config::read(&f))
        .map(|text| parse(&text))
        .unwrap_or_default()
}

fn save(remembered: &Remembered) {
    if let Some(file) = crate::config::file(STATE) {
        crate::config::write(&file, &text(remembered));
    }
}

/// The state file's text: `version=0.1.0` and `program=/path/vitral`, one
/// a line.
fn text(remembered: &Remembered) -> String {
    let clean = |v: &str| -> String { v.chars().filter(|c| !c.is_control()).collect() };
    let mut text = String::new();
    if let Some(version) = &remembered.version {
        text += &format!("version={}\n", clean(version));
    }
    if let Some(program) = &remembered.program {
        text += &format!("program={}\n", clean(program));
    }
    text
}

fn parse(text: &str) -> Remembered {
    let mut remembered = Remembered::default();
    for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
        match (name.trim(), value.trim()) {
            (_, "") => {}
            ("version", v) => remembered.version = Some(v.chars().take(64).collect()),
            ("program", p) => remembered.program = Some(p.to_owned()),
            _ => {}
        }
    }
    remembered
}

#[cfg(test)]
mod tests;
