// SPDX-License-Identifier: AGPL-3.0-only
//! Where the application keeps what it remembers, beside Vitral's identity:
//! `%APPDATA%\Vitral` on Windows, `~/.config/vitral` elsewhere. A failure to
//! read or write only means nothing is remembered.

use std::path::{Path, PathBuf};

/// The file `name` in the application's folder.
pub fn file(name: &str) -> Option<PathBuf> {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let dir = if cfg!(windows) {
        env("APPDATA").map(|d| PathBuf::from(d).join("Vitral"))
    } else {
        env("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|d| d.join("vitral"))
    };
    dir.map(|d| d.join(name))
}

/// The text of `file`, if it can be read.
pub fn read(file: &Path) -> Option<String> {
    std::fs::read_to_string(file).ok()
}

/// Writes `text` to `file`, making its folder if needed.
pub fn write(file: &Path, text: &str) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, text);
}
