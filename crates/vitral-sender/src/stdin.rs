// SPDX-License-Identifier: AGPL-3.0-only
//! A sender's commands, typed on its standard input by the program that
//! runs it, and what the sender does when that input ends.
//!
//! `vitral_transport::stdin` reads standard input and hands over the lines
//! after [`COMMAND`]; this module gives them their meaning for the senders:
//! commands the sender gives itself ([`order`]), [`KEEP`], and the work that
//! runs before the program ends with its input ([`goodbye_at_exit`],
//! [`undo_at_exit`]).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub use vitral_transport::stdin::COMMAND;

/// The command ([`COMMAND`]) that has the program end with its input
/// without undoing what it changed. Vitral's application sends it when
/// sharing pauses, so the virtual monitor survives until sharing resumes:
/// removing a monitor and adding one again in quick succession can stop
/// the virtual display driver.
pub const KEEP: &str = "keep";

/// Set once [`KEEP`] was typed.
static KEEPS: AtomicBool = AtomicBool::new(false);

/// Held while typed commands are taken from standard input, so that a
/// [`KEEP`] taken by [`commands`] is recorded before the end of the input
/// looks for it ([`at_input_end`]).
static TAKING: Mutex<()> = Mutex::new(());

/// Something to run once before the program ends with its input.
type AtExit = Box<dyn FnOnce() + Send>;

/// The commands typed on standard input since the last call, without
/// [`COMMAND`] and without [`KEEP`], such as `mode 03d8-074a-1820-d4e1
/// mirror` from Vitral's application, then those the program gave itself
/// ([`order`]), in the order they came.
pub fn commands() -> Vec<String> {
    let mut all = typed();
    {
        let mut ordered = crate::lock(ordered());
        all.append(&mut ordered);
    }
    all
}

/// The commands typed since the last call, but [`KEEP`], which is recorded.
fn typed() -> Vec<String> {
    let _taking = TAKING.lock();
    let mut typed = vitral_transport::stdin::commands();
    typed.retain(|command| {
        let keep = command == KEEP;
        if keep {
            KEEPS.store(true, Ordering::SeqCst);
        }
        !keep
    });
    typed
}

/// The commands the program gave itself, not yet taken.
fn ordered() -> &'static Mutex<Vec<String>> {
    static ORDERED: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    ORDERED.get_or_init(Mutex::default)
}

/// Gives the program a command as if typed after [`COMMAND`]: for what a
/// device asks for itself, done as the application would have it done.
pub fn order(command: &str) {
    let mut ordered = crate::lock(ordered());
    ordered.push(command.to_owned());
}

/// What runs when the program ends with its input, after the goodbyes,
/// unless [`KEEP`] was typed.
fn undos() -> &'static Mutex<Vec<AtExit>> {
    static UNDOS: OnceLock<Mutex<Vec<AtExit>>> = OnceLock::new();
    UNDOS.get_or_init(Mutex::default)
}

/// What runs first when the program ends with its input.
fn goodbyes() -> &'static Mutex<Vec<AtExit>> {
    static GOODBYES: OnceLock<Mutex<Vec<AtExit>>> = OnceLock::new();
    GOODBYES.get_or_init(Mutex::default)
}

/// Asks for `goodbye` to run before the program ends with its standard
/// input, before what is undone, and also when [`KEEP`] keeps what it
/// changed: for telling receivers that the program stops.
pub fn goodbye_at_exit(goodbye: impl FnOnce() + Send + 'static) {
    let mut list = crate::lock(goodbyes());
    list.push(Box::new(goodbye));
}

/// Asks for `undo` to run before the program ends with its standard input:
/// for what it changed on the computer, such as a monitor it added.
pub fn undo_at_exit(undo: impl FnOnce() + Send + 'static) {
    let mut list = crate::lock(undos());
    list.push(Box::new(undo));
}

/// Ends the program when its standard input ends, after the goodbyes and,
/// unless [`KEEP`] was typed, what is undone: for a sender run by Vitral's
/// application, which, however it stops, takes the sender with it.
pub fn exit_when_input_ends() {
    vitral_transport::stdin::at_input_end(at_input_end);
    vitral_transport::stdin::exit_when_input_ends();
}

/// Runs the goodbyes and, unless [`KEEP`] was typed, what is undone.
fn at_input_end() {
    // A KEEP typed just before the end is still waiting to be taken.
    drop(typed());
    run(goodbyes());
    if !KEEPS.load(Ordering::SeqCst) {
        run(undos());
    }
}

/// Runs what `list` holds, once.
fn run(list: &Mutex<Vec<AtExit>>) {
    let list = list.lock().map(|mut l| std::mem::take(&mut *l));
    for undo in list.unwrap_or_default() {
        undo();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn what_is_asked_runs_once_in_order() {
        let list: Mutex<Vec<AtExit>> = Mutex::new(Vec::new());
        let order = Arc::new(Mutex::new(Vec::new()));
        for n in 0..3 {
            let order = Arc::clone(&order);
            list.lock()
                .unwrap()
                .push(Box::new(move || order.lock().unwrap().push(n)));
        }
        run(&list);
        run(&list);
        assert_eq!(*order.lock().unwrap(), vec![0, 1, 2]);
    }

    #[test]
    fn commands_the_program_gives_itself_come_after_those_typed() {
        order("mode a mirror");
        order("mode b extend");
        let taken = commands();
        let at = |c: &str| taken.iter().position(|x| x == c);
        assert!(at("mode a mirror") < at("mode b extend"));
        assert!(commands().iter().all(|c| !c.starts_with("mode a")));
    }
}
