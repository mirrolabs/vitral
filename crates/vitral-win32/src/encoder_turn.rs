// SPDX-License-Identifier: AGPL-3.0-only
//! Encoders are made, started and ended one at a time, in the whole
//! program. Intel's encoder (`mfx_media_merit_64.dll`) stopped the program
//! with an access violation when one was made on a thread while another was
//! made on another: as the sender checked in the background which encoders
//! work, and started a video area's next encoder while the last one coded.
//! A thread that already has the turn keeps it, as when an encoder that
//! fails to start is ended while being made.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

static TURN: Mutex<()> = Mutex::new(());

thread_local! {
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// The turn, held until dropped.
pub struct Turn {
    guard: Option<MutexGuard<'static, ()>>,
}

/// Waits for the turn, unless this thread has it.
pub fn take() -> Turn {
    if HELD.with(Cell::get) {
        return Turn { guard: None };
    }
    let guard = TURN.lock().unwrap_or_else(|e| e.into_inner());
    HELD.with(|h| h.set(true));
    Turn { guard: Some(guard) }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if self.guard.take().is_some() {
            HELD.with(|h| h.set(false));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    #[test]
    fn one_thread_at_a_time_has_the_turn_and_keeps_it_when_asking_again() {
        let inside = Arc::new(AtomicU32::new(0));
        let most = Arc::new(AtomicU32::new(0));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let (inside, most) = (Arc::clone(&inside), Arc::clone(&most));
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        let _turn = take();
                        // Asked again on the same thread: no wait.
                        let _again = take();
                        let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        std::thread::yield_now();
                        inside.fetch_sub(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1);
    }
}
