// SPDX-License-Identifier: AGPL-3.0-only
//! A value found in another thread, which a link waits for: the video
//! codecs a sender offers, looked for while its links open.
//!
//! The wait has a limit: a search that hangs (a graphics driver whose
//! encoders never answer) must not keep every device from connecting.
//! Once one wait ran out, the next ones take the value only if it is set
//! by then, without waiting: the search may still end, for the links that
//! come after it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// A value set once, which [`Later::wait_for`] waits for.
#[derive(Debug, Default)]
pub struct Later<T> {
    value: Mutex<Option<T>>,
    set: Condvar,
    /// A wait ran out before the value was set.
    late: AtomicBool,
}

impl<T: Copy> Later<T> {
    /// Sets the value, if not set yet, and wakes those waiting for it.
    pub fn set(&self, value: T) {
        let mut held = crate::lock(&self.value);
        held.get_or_insert(value);
        self.set.notify_all();
    }

    /// The value, once set, waiting at most `within`; at once, once a wait
    /// ran out. `None` if it is not set by then, or can no longer be.
    pub fn wait_for(&self, within: Duration) -> Option<T> {
        let held = self.value.lock().ok()?;
        let within = match self.late.load(Ordering::Relaxed) {
            true => Duration::ZERO,
            false => within,
        };
        let (held, _) = self
            .set
            .wait_timeout_while(held, within, |v| v.is_none())
            .ok()?;
        if held.is_none() {
            self.late.store(true, Ordering::Relaxed);
        }
        *held
    }

    /// Whether a wait ran out before the value was set.
    pub fn was_late(&self) -> bool {
        self.late.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;
    use std::time::Instant;

    const WITHIN: Duration = Duration::from_secs(5);

    #[test]
    fn a_value_set_in_another_thread_is_waited_for() {
        let later = Arc::new(Later::default());
        let setter = Arc::clone(&later);
        let set = thread::spawn(move || setter.set(7u32));
        assert_eq!(later.wait_for(WITHIN), Some(7));
        set.join().unwrap();
        // Set once: a later value is ignored.
        later.set(9);
        assert_eq!(later.wait_for(WITHIN), Some(7));
        assert!(!later.was_late());
    }

    #[test]
    fn a_search_that_never_ends_is_waited_for_once_within_the_limit() {
        // A probe that never returns: it holds the setter and waits for
        // something that never comes.
        let later = Arc::new(Later::<u32>::default());
        let (_never, hung) = std::sync::mpsc::channel::<()>();
        let probe = Arc::clone(&later);
        thread::spawn(move || {
            let _ = hung.recv();
            probe.set(1);
        });
        let within = Duration::from_millis(100);
        let began = Instant::now();
        assert_eq!(later.wait_for(within), None);
        let waited = began.elapsed();
        assert!(waited >= within && waited < WITHIN, "waited {waited:?}");
        assert!(later.was_late());
        // The next link does not wait again.
        let began = Instant::now();
        assert_eq!(later.wait_for(WITHIN), None);
        assert!(began.elapsed() < WITHIN / 2);
    }

    #[test]
    fn a_search_that_ends_late_serves_the_links_after_it() {
        let later = Later::default();
        assert_eq!(later.wait_for(Duration::from_millis(10)), None);
        later.set(3u32);
        assert_eq!(later.wait_for(WITHIN), Some(3));
    }

    #[test]
    fn a_value_is_set_after_a_thread_panicked_holding_the_lock() {
        let later = Arc::new(Later::<u32>::default());
        let held = Arc::clone(&later);
        let _ = thread::spawn(move || {
            let _guard = held.value.lock();
            panic!("poisoning the lock");
        })
        .join();
        assert!(later.value.is_poisoned());
        later.set(7);
        assert_eq!(*crate::lock(&later.value), Some(7));
    }
}
