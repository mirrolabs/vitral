// SPDX-License-Identifier: AGPL-3.0-only
//! A record of how the application ended when it should not have: a panic,
//! with where it happened, or the window system's error, appended to the
//! file `crash.log` in the application's folder ([`crate::config`]). The
//! window has no console, so this is where such an end can be read.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

/// The most the file grows to before it starts again.
const MOST: u64 = 256 * 1024;

/// Records panics from now on, before the program ends with them.
pub fn record_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        record(&format!("panic: {info}\n{backtrace}"));
        previous(info);
    }));
}

/// Appends `what` to the record, with the time and the version.
pub fn record(what: &str) {
    let Some(file) = crate::config::file("crash.log") else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let start_again = std::fs::metadata(&file).is_ok_and(|m| m.len() > MOST);
    let opened = std::fs::OpenOptions::new()
        .create(true)
        .append(!start_again)
        .write(true)
        .truncate(start_again)
        .open(&file);
    let Ok(mut out) = opened else {
        return;
    };
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let _ = writeln!(
        out,
        "--- {seconds} (Unix time), Vitral {}\n{what}",
        env!("CARGO_PKG_VERSION")
    );
}
