// SPDX-License-Identifier: AGPL-3.0-only
//! Runs one of Vitral's programs (`vitral-display`, `vitral-receiver`) and
//! turns what it writes into [`ProgramEvent`]s; types the pairing code it asks for.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::events::{self, ProgramEvent};
use crate::session_log::SessionLog;
use vitral_transport::log_lines;

/// A running program.
pub struct Runner {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    events: Receiver<ProgramEvent>,
    /// The run's log, which also says how the program ended.
    log: SessionLog,
    /// The program's exit code, once it ended.
    exit_code: Option<i32>,
}

impl Runner {
    /// Starts `program` with `args` and the environment variables `env`;
    /// `wake` is called when it says something, to redraw the window.
    pub fn start(
        program: &Path,
        args: &[String],
        env: &[(&str, String)],
        wake: impl Fn() + Send + Clone + 'static,
    ) -> io::Result<Self> {
        let mut command = Command::new(program);
        command
            .args(args)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // On Windows, no console window opens for it.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let (sender, events) = mpsc::channel();
        let log = SessionLog::start(program);
        if let Some(out) = child.stderr.take() {
            read_events(out, sender.clone(), wake.clone(), log.clone(), true);
        }
        if let Some(out) = child.stdout.take() {
            read_events(out, sender, wake, log.clone(), false);
        }
        let stdin = child.stdin.take();
        Ok(Self {
            child: Some(child),
            stdin,
            events,
            log,
            exit_code: None,
        })
    }

    /// What the program said since the last call. Once it ended, its log
    /// says how: a program that ends with no word of why, as one that
    /// crashed, is then told from one that was told to stop.
    pub fn poll(&mut self) -> Vec<ProgramEvent> {
        let events: Vec<ProgramEvent> = self.events.try_iter().collect();
        if events.iter().any(|e| matches!(e, ProgramEvent::Ended)) {
            self.say_how_it_ended();
        }
        events
    }

    /// Writes how the program ended in its log, waiting a moment for it to
    /// end once its output did.
    fn say_how_it_ended(&mut self) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if started.elapsed() < Duration::from_millis(500) => {
                    thread::sleep(Duration::from_millis(20));
                }
                _ => break None,
            }
        };
        self.exit_code = status.and_then(|s| s.code());
        let how = match self.exit_code {
            Some(0) => "it ended normally (exit code 0)".to_owned(),
            // Windows' codes are best read in hexadecimal: 0xC0000005 is an
            // access violation, 0xC0000409 a program that stopped itself.
            Some(code) => format!("it ended with exit code {code} ({:#010X})", code as u32),
            None => "how it ended is not known".to_owned(),
        };
        self.log.write(&format!("vitral: the program ended: {how}"));
    }

    /// Writes what the application says about this run (`vitral: …`) in
    /// its log, among the program's lines.
    pub fn note(&self, line: &str) {
        self.log.write(&format!("vitral: {line}"));
    }

    /// True if the program ended on an access violation (0xC0000005),
    /// as when a graphics card's video encoder fails inside its driver.
    pub fn crashed(&self) -> bool {
        self.exit_code
            .is_some_and(|code| code as u32 == ACCESS_VIOLATION)
    }

    /// Gives the program a command, on a line of its input of its own that
    /// starts with [`COMMAND`].
    pub fn command(&mut self, command: &str) -> io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::other("the program takes no input"))?;
        writeln!(stdin, "{COMMAND}{command}")?;
        stdin.flush()
    }

    /// Types the pairing code the program asks for.
    pub fn type_code(&mut self, code: &str) -> io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::other("the program takes no input"))?;
        writeln!(stdin, "{code}")?;
        stdin.flush()
    }

    /// Closes the program's input and waits for it to exit (removing any
    /// virtual monitors it added) in a background thread, returning a handle
    /// the caller can join before starting a replacement sender.
    pub fn stop_in_background(mut self) -> Option<thread::JoinHandle<()>> {
        let child = self.child.take()?;
        stop_child(child, self.stdin.take())
    }
}

/// Removes any virtual monitors left behind if the Windows sender crashed or
/// had to be force-killed before its own exit cleanup could run.
#[cfg(windows)]
pub fn remove_leftover_displays() {
    if let Ok(driver) = vitral_win32::display_driver::Driver::open() {
        let _ = driver.remove_all();
    }
}

#[cfg(not(windows))]
pub fn remove_leftover_displays() {}

/// Closes `stdin` so `child` exits cleanly and undoes its changes, killing it
/// if it has not exited within [`ENDS_WITHIN`]. If it exited abnormally or had
/// to be killed, removes any leftover Windows virtual displays directly.
fn stop_child(mut child: Child, stdin: Option<ChildStdin>) -> Option<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("stopping".into())
        .spawn(move || {
            drop(stdin);
            let started = Instant::now();
            while started.elapsed() < ENDS_WITHIN {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        if !status.success() {
                            remove_leftover_displays();
                        }
                        return;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(50)),
                    Err(_) => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            remove_leftover_displays();
        })
        .ok()
}

/// Windows' exit code of a program stopped by an access violation.
const ACCESS_VIOLATION: u32 = 0xC000_0005;

/// What starts a line of a program's input that is a command rather than a
/// pairing code, as the senders read it (`vitral_transport::secure::COMMAND`).
const COMMAND: &str = "command ";

/// How long a program may take to end once its input is closed, undoing
/// what it changed (such as a virtual monitor it added), before it is
/// stopped.
const ENDS_WITHIN: Duration = Duration::from_secs(5);

impl Drop for Runner {
    /// Closes the program's input, which ends it, and stops it if it has
    /// not ended in time; in a thread of its own, so the window never waits.
    fn drop(&mut self) {
        let Some(child) = self.child.take() else {
            return;
        };
        let _ = stop_child(child, self.stdin.take());
    }
}

/// Reads `out` in a thread of its own, line by line, into events. The
/// question for a pairing code ends without a line end, so it is looked for
/// in what has come so far. Only the error stream sends [`ProgramEvent::Ended`].
/// Every line also goes to the run's `log`.
fn read_events(
    mut out: impl Read + Send + 'static,
    events: Sender<ProgramEvent>,
    wake: impl Fn() + Send + 'static,
    log: SessionLog,
    last: bool,
) {
    thread::spawn(move || {
        let mut pending = String::new();
        let mut buf = [0u8; 4096];
        // Throttle UI repaints driven purely by log/stats lines so a quiet
        // tray or background window never burns CPU on high-rate log traffic.
        let mut last_log_wake: Option<Instant> = None;
        const LOG_WAKE_GAP: Duration = Duration::from_millis(250);
        loop {
            let n = match out.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            pending.push_str(&String::from_utf8_lossy(&buf[..n]));
            let mut urgent = false;
            let mut saw_log = false;
            while let Some(end) = pending.find('\n') {
                let line: String = pending.drain(..=end).collect();
                if !line.trim().is_empty() && !is_qr_line(&line) {
                    log.write(&line);
                    let event = events::parse(&line);
                    if matches!(event, ProgramEvent::Log(_)) {
                        saw_log = true;
                    } else {
                        urgent = true;
                    }
                    let _ = events.send(event);
                }
            }
            if pending.contains(log_lines::ASK_CODE) {
                pending.clear();
                let _ = events.send(ProgramEvent::AskCode);
                urgent = true;
            }
            if urgent || (saw_log && last_log_wake.is_none_or(|t| t.elapsed() >= LOG_WAKE_GAP)) {
                last_log_wake = Some(Instant::now());
                wake();
            }
        }
        if last {
            let _ = events.send(ProgramEvent::Ended);
            wake();
        }
    });
}

/// The terminal's QR code, drawn with block characters: the window draws its
/// own.
fn is_qr_line(line: &str) -> bool {
    line.chars().any(|c| matches!(c, '█' | '▀' | '▄'))
}

/// Where a program of Vitral is: next to this application, then in the
/// build directory of the source tree, then on the `PATH`.
pub fn locate(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(&file)));
    let built = PathBuf::from("target/release").join(&file);
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(&file));
    beside
        .into_iter()
        .chain(std::iter::once(built))
        .chain(on_path)
        .find(|p| p.is_file())
}
