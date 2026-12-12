// SPDX-License-Identifier: AGPL-3.0-only
//! Locking a mutex whose holder may have panicked.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks `mutex`, also after a thread panicked while it held it.
///
/// What the senders keep under their locks is plain data (a list, a slot,
/// a flag) that a panic leaves usable, so it is used rather than the
/// operation skipped.
pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::*;

    /// Poisons `mutex` by panicking in a thread that holds it.
    fn poison<T: Send + 'static>(mutex: &Arc<Mutex<T>>) {
        let held = Arc::clone(mutex);
        let _ = thread::spawn(move || {
            let _guard = held.lock();
            panic!("poisoning the lock");
        })
        .join();
        assert!(mutex.is_poisoned());
    }

    #[test]
    fn a_poisoned_lock_is_taken_all_the_same() {
        let mutex = Arc::new(Mutex::new(vec![1]));
        poison(&mutex);
        lock(&mutex).push(2);
        assert_eq!(*lock(&mutex), [1, 2]);
    }
}
