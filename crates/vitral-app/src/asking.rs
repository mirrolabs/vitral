// SPDX-License-Identifier: AGPL-3.0-only
//! Asking the sender what this computer has (its graphics cards, its
//! monitors) in a thread of its own: starting a program and asking the
//! system takes up to a second, and the window never waits.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// An answer that comes later.
pub struct Asking<T> {
    found: Vec<T>,
    pending: Option<Receiver<Vec<T>>>,
}

impl<T> Default for Asking<T> {
    fn default() -> Self {
        Self {
            found: Vec::new(),
            pending: None,
        }
    }
}

impl<T> Asking<T> {
    /// An answer that is already known, with no background process needed.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub fn ready(found: Vec<T>) -> Self {
        Self {
            found,
            pending: None,
        }
    }

    /// An answer still to come, given through the sender returned.
    #[cfg(test)]
    pub fn later() -> (Self, mpsc::Sender<Vec<T>>) {
        let (send, pending) = mpsc::channel();
        let asked = Self {
            found: Vec::new(),
            pending: Some(pending),
        };
        (asked, send)
    }

    /// What was found so far: nothing until the answer comes.
    pub fn found(&mut self) -> &[T] {
        if let Some(found) = self.pending.as_ref().and_then(|p| p.try_recv().ok()) {
            self.found = found;
            self.pending = None;
        }
        &self.found
    }

    /// True while a background probe is still running and has not answered yet.
    pub fn is_pending(&mut self) -> bool {
        let _ = self.found();
        self.pending.is_some()
    }
}

impl<T: Send + 'static> Asking<T> {
    /// Starts running `program` with `arg`, if there is a program, and
    /// reading its lines with `read`; `wake` redraws the window when the
    /// answer comes.
    pub fn start(
        program: Option<PathBuf>,
        arg: &'static str,
        read: fn(&[String]) -> Vec<T>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (send, pending) = mpsc::channel();
        let asked = thread::Builder::new()
            .name(format!("asking {arg}"))
            .spawn(move || {
                let found = program.map(|p| read(&lines(&p, arg))).unwrap_or_default();
                if send.send(found).is_ok() {
                    wake();
                }
            });
        Self {
            found: Vec::new(),
            pending: asked.is_ok().then_some(pending),
        }
    }
}

/// The lines `program` writes when run with `arg`; none if it cannot run.
fn lines(program: &Path, arg: &str) -> Vec<String> {
    let mut command = Command::new(program);
    command.arg(arg);
    // On Windows, no console window opens for it.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(output) = command.output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_answers_immediately_and_is_not_pending() {
        let mut asked = Asking::ready(vec![true]);
        assert!(!asked.is_pending());
        assert_eq!(asked.found(), &[true]);
    }

    #[test]
    fn pending_channel_resolves_once_answer_arrives() {
        let (tx, rx) = mpsc::channel();
        let mut asked = Asking {
            found: Vec::new(),
            pending: Some(rx),
        };
        assert!(asked.is_pending());
        assert!(asked.found().is_empty());
        tx.send(vec![true]).unwrap();
        assert!(!asked.is_pending());
        assert_eq!(asked.found(), &[true]);
    }
}
