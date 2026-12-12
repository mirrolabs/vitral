// SPDX-License-Identifier: AGPL-3.0-only
//! Standard input, read by one thread for the whole program.
//!
//! A program run by Vitral's application reads two kinds of lines there:
//! pairing codes, which [`crate::secure::TerminalPairing`] asks for, and
//! commands, which start with [`COMMAND`]. One thread reads both, so that a
//! pairing question nobody answers can be given up, and so that the program
//! can end when its standard input ends ([`exit_when_input_ends`]).
//!
//! What a command means, and what a program does before it ends, belongs to
//! the program (`vitral_sender::stdin` for the senders).

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};

/// What starts a line of standard input that is a command for the program
/// ([`commands`]) rather than a pairing code.
pub const COMMAND: &str = "command ";

/// Set when the program ends with its standard input.
static EXIT_WHEN_INPUT_ENDS: AtomicBool = AtomicBool::new(false);

/// What the program runs when its standard input ends, before it exits
/// ([`at_input_end`]).
static AT_INPUT_END: OnceLock<fn()> = OnceLock::new();

/// The lines of standard input, as the reading thread sorts them: pairing
/// codes, then commands without [`COMMAND`]. The thread starts on first use.
fn lines() -> &'static (Mutex<mpsc::Receiver<String>>, Mutex<mpsc::Receiver<String>>) {
    type Lines = (Mutex<mpsc::Receiver<String>>, Mutex<mpsc::Receiver<String>>);
    static LINES: OnceLock<Lines> = OnceLock::new();
    LINES.get_or_init(|| {
        let (typed, codes) = mpsc::channel();
        let (ordered, commands) = mpsc::channel();
        let read = move || {
            for line in io::stdin().lines() {
                let Ok(line) = line else {
                    break;
                };
                let sent = match line.strip_prefix(COMMAND) {
                    Some(command) => ordered.send(command.to_owned()).is_ok(),
                    None => typed.send(line).is_ok(),
                };
                if !sent {
                    break;
                }
            }
            if EXIT_WHEN_INPUT_ENDS.load(Ordering::SeqCst) {
                if let Some(at_end) = AT_INPUT_END.get() {
                    at_end();
                }
                std::process::exit(0);
            }
        };
        // As `std::thread::spawn` does, with a name.
        std::thread::Builder::new()
            .name("vitral-stdin".into())
            .spawn(read)
            .expect("failed to spawn thread");
        (Mutex::new(codes), Mutex::new(commands))
    })
}

/// The lines typed on standard input that are not commands: the answers to
/// [`crate::secure::TerminalPairing`]'s questions.
pub(crate) fn typed_lines() -> &'static Mutex<mpsc::Receiver<String>> {
    &lines().0
}

/// The commands typed on standard input since the last call, without
/// [`COMMAND`], in the order they came; for example
/// `mode 03d8-074a-1820-d4e1 mirror` from Vitral's application.
pub fn commands() -> Vec<String> {
    lines()
        .1
        .lock()
        .map(|c| c.try_iter().collect())
        .unwrap_or_default()
}

/// Ends the program when its standard input ends: for a program run by
/// another one, such as Vitral's application, which types the pairing codes
/// and, however it stops, takes this one with it. What [`at_input_end`] set
/// runs first.
pub fn exit_when_input_ends() {
    EXIT_WHEN_INPUT_ENDS.store(true, Ordering::SeqCst);
    lines();
}

/// Sets what the program runs when its standard input ends, before
/// [`exit_when_input_ends`] exits. Only the first call counts.
pub fn at_input_end(at_end: fn()) {
    let _ = AT_INPUT_END.set(at_end);
}
