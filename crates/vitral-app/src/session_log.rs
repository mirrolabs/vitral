// SPDX-License-Identifier: AGPL-3.0-only
//! Rotating session log for the program the application runs
//! (`vitral-windows.log`, `vitral-windows.prev.log` and
//! `vitral-windows.prev2.log` in [`crate::config`]).
//!
//! Each start of the program, and each time the active log reaches
//! [`ROTATE_AT`] (2 MiB), shifts the logs one generation back: `<name>.log`
//! becomes `<name>.prev.log`, which becomes `<name>.prev2.log`, and a fresh
//! `<name>.log` opens. A program started again keeps the log of the run
//! before it, and of the one before that, while disk usage stays bounded
//! (at most 3 files of [`ROTATE_AT`]). The first line says when the run
//! started, in UTC, as the lines after it say only the seconds since.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Maximum bytes in the active log before rotating to `.prev.log`.
const ROTATE_AT: u64 = 2 * 1024 * 1024;

struct State {
    path: PathBuf,
    file: Option<File>,
    written: u64,
    limit: u64,
}

impl State {
    fn rotate(&mut self) {
        self.file = None;
        shift(&self.path);
        self.file = File::create(&self.path).ok();
        self.written = 0;
    }

    fn write_line(&mut self, line: &str) {
        if self.written >= self.limit {
            self.rotate();
        }
        if let Some(out) = self.file.as_mut() {
            if writeln!(out, "{line}").is_ok() {
                self.written += line.len() as u64 + 1;
            }
        }
    }
}

/// Moves the logs at `path` one generation back: the oldest kept,
/// `.prev2.log`, goes; `.prev.log` takes its place, and `path` takes
/// `.prev.log`'s. Nothing is left at `path`.
fn shift(path: &Path) {
    let (prev, prev2) = (generation(path, "prev"), generation(path, "prev2"));
    let _ = fs::remove_file(&prev2);
    let _ = fs::rename(&prev, &prev2);
    let _ = fs::remove_file(&prev);
    if path.exists() && fs::rename(path, &prev).is_err() {
        let _ = fs::copy(path, &prev);
    }
}

/// The log of an earlier generation, `<stem>.<which>.log`, beside `path`.
fn generation(path: &Path, which: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(|| "program".into(), |s| s.to_string_lossy().into_owned());
    path.with_file_name(format!("{stem}.{which}.log"))
}

/// The log of one run, shared by the threads that read the program.
#[derive(Clone, Default)]
pub struct SessionLog {
    state: Option<Arc<Mutex<State>>>,
    started: Option<Instant>,
}

impl SessionLog {
    /// Starts the log of `program` again, the logs of its earlier runs moved
    /// one generation back; without a folder for it, nothing is written.
    pub fn start(program: &Path) -> Self {
        let name = program
            .file_stem()
            .map_or_else(|| "program".into(), |s| s.to_string_lossy().into_owned());
        let Some(path) = crate::config::file(&format!("{name}.log")) else {
            return Self::default();
        };
        Self::at_path(path, ROTATE_AT)
    }

    fn at_path(path: PathBuf, limit: u64) -> Self {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        shift(&path);
        let file = File::create(&path).ok();
        let state = file.map(|f| {
            Arc::new(Mutex::new(State {
                path,
                file: Some(f),
                written: 0,
                limit: limit.max(1),
            }))
        });
        let log = Self {
            state,
            started: Some(Instant::now()),
        };
        log.write(&format!(
            "vitral: the log starts at {}",
            crate::report::now_utc()
        ));
        log
    }

    /// Writes `line` as the program said it, rotating past [`ROTATE_AT`].
    pub fn write(&self, line: &str) {
        let Some(state) = &self.state else {
            return;
        };
        let Ok(mut state) = state.lock() else {
            return;
        };
        let line = stamped(self.started, line.trim_end());
        state.write_line(&line);
    }
}

/// `line` after the seconds since `started`, to the millisecond.
fn stamped(started: Option<Instant>, line: &str) -> String {
    match started {
        Some(started) => format!("{:8.3} {line}", started.elapsed().as_secs_f64()),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_begins_with_the_seconds_since_the_start() {
        let line = stamped(Some(Instant::now()), "vitral-windows: showing a monitor");
        assert!(line.starts_with("   0.0"), "{line}");
        assert!(line.ends_with(" vitral-windows: showing a monitor"));
        assert_eq!(stamped(None, "a"), "a");
    }

    #[test]
    fn a_log_without_a_file_takes_lines_quietly() {
        SessionLog::default().write("vitral-windows: showing a monitor");
    }

    #[test]
    fn log_rotates_past_limit_keeping_recent_lines() {
        let dir = std::env::temp_dir().join(format!("vitral-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("vitral-windows.log");
        let log = SessionLog::at_path(path.clone(), 80);
        for i in 0..8 {
            log.write(&format!("line-{i}-payload-for-rotation-check"));
        }
        let current = fs::read_to_string(&path).unwrap();
        let prev = fs::read_to_string(generation(&path, "prev")).unwrap();
        assert!(current.contains("line-7"), "latest line kept: {current}");
        assert!(!prev.is_empty(), "previous generation preserved");
        assert!(current.len() < 160, "active file stays bounded");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_start_keeps_the_logs_of_the_two_runs_before() {
        let dir = std::env::temp_dir().join(format!("vitral-log-runs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("vitral-windows.log");
        for run in 0..4 {
            SessionLog::at_path(path.clone(), ROTATE_AT).write(&format!("run {run}"));
        }
        let read = |which: &str| fs::read_to_string(generation(&path, which)).unwrap();
        let current = fs::read_to_string(&path).unwrap();
        assert!(current.contains("run 3"), "{current}");
        assert!(read("prev").contains("run 2"));
        assert!(read("prev2").contains("run 1"));
        // Three generations at most: the first run's log is gone.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        // Each run's log says when it started.
        assert!(current.contains("vitral: the log starts at ") && current.contains(" UTC"));
        let _ = fs::remove_dir_all(&dir);
    }
}
