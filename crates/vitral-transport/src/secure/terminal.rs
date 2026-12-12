// SPDX-License-Identifier: AGPL-3.0-only
//! Pairing through the terminal, and this computer's name.

use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::{random_code, Pairing, HANDSHAKE_TIMEOUT};
use crate::log_lines;
use crate::stdin::typed_lines;

/// Pairing through the terminal: the receiver prints the code, the sender
/// asks for it on standard input. A preset code skips both, for scripts.
///
/// One question is open at a time: a device that asks while another one's
/// question waits takes its place, and the first one's pairing is given up
/// (its page shows a new code when asked). A question nobody answers is
/// given up after `HANDSHAKE_TIMEOUT`.
#[derive(Debug, Default, Clone)]
pub struct TerminalPairing {
    /// Code to use instead of a random one (receiver) or of asking (sender).
    pub preset: Option<String>,
}

impl Pairing for TerminalPairing {
    fn new_code(&mut self) -> io::Result<String> {
        match &self.preset {
            Some(code) => Ok(code.clone()),
            None => random_code(),
        }
    }

    fn show_code(&mut self, code: &str) {
        eprintln!();
        eprintln!("  {}", log_lines::show_code(code));
        eprintln!("  Type this code on that device to allow it.");
        eprintln!();
    }

    fn ask_code(&mut self) -> io::Result<String> {
        if let Some(code) = &self.preset {
            return Ok(code.clone());
        }
        let lines = typed_lines();
        // The newest question is the open one.
        static QUESTION: AtomicU64 = AtomicU64::new(0);
        let this = QUESTION.fetch_add(1, Ordering::SeqCst) + 1;
        let lock = || lines.lock().map_err(|_| io::Error::other("lock poisoned"));
        // What was typed before this question is not its answer.
        while lock()?.try_recv().is_ok() {}
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        let next = || loop {
            if QUESTION.load(Ordering::SeqCst) != this {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "another device asked to pair; this one was given up",
                ));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                eprintln!();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "no pairing code was typed in time",
                ));
            }
            // Short waits, to notice a newer question.
            match lock()?.recv_timeout(left.min(Duration::from_millis(200))) {
                Ok(line) => return Ok(Some(line)),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        ask_code(next, &mut io::stderr())
    }
}

/// Asks on `output` for the six digits the receiver shows, until a line of
/// `input` holds exactly six digits. Spaces and other separators are ignored,
/// and empty or incomplete lines (such as a stray Enter) are asked again
/// instead of costing a pairing attempt.
pub fn read_code(input: &mut impl io::BufRead, output: &mut impl Write) -> io::Result<String> {
    let next = || {
        let mut line = String::new();
        Ok((input.read_line(&mut line)? != 0).then_some(line))
    };
    ask_code(next, output)
}

/// [`read_code`] over any source of lines; `None` is the end of the input.
fn ask_code(
    mut next_line: impl FnMut() -> io::Result<Option<String>>,
    output: &mut impl Write,
) -> io::Result<String> {
    loop {
        write!(output, "{} ", log_lines::ASK_CODE)?;
        output.flush()?;
        let Some(line) = next_line()? else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no terminal to type the pairing code in: new devices can only pair \
                 with a program started from a terminal",
            ));
        };
        let digits: String = line.chars().filter(char::is_ascii_digit).collect();
        if digits.len() == 6 {
            return Ok(digits);
        }
        if !line.trim().is_empty() {
            writeln!(output, "The code has six digits.")?;
        }
    }
}

/// This computer's name, announced to peers when pairing.
pub fn host_name() -> String {
    let from_env = ["HOSTNAME", "COMPUTERNAME"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|n| !n.trim().is_empty()));
    from_env
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}
