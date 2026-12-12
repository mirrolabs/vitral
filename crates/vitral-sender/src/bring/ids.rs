// SPDX-License-Identifier: AGPL-3.0-only
//! The identifiers devices know windows by: small numbers this program
//! gives, never the desktop's own handles, so that a device can only name a
//! window this program listed, and a handle never travels.

use std::collections::HashMap;

/// The identifier of each window listed, by the desktop's key for it.
#[derive(Debug, Default)]
pub struct Ids {
    by_key: HashMap<u64, u32>,
    /// The last identifier given.
    last: u32,
}

impl Ids {
    /// The identifiers of the windows of `keys`, in the same order: the one
    /// a window had while it stays listed, a new one for a window new to
    /// the list. Windows no longer listed are forgotten, and their
    /// identifiers are not given again soon: a device that names a closed
    /// window names none.
    pub fn assign(&mut self, keys: &[u64]) -> Vec<u32> {
        let mut kept = HashMap::with_capacity(keys.len());
        let ids = keys
            .iter()
            .map(|&key| {
                let id = match self.by_key.get(&key).or_else(|| kept.get(&key)) {
                    Some(&id) => id,
                    None => self.fresh(&kept),
                };
                kept.insert(key, id);
                id
            })
            .collect();
        self.by_key = kept;
        ids
    }

    /// The desktop's key of window `id`, if it is listed.
    pub fn key(&self, id: u32) -> Option<u64> {
        self.by_key
            .iter()
            .find(|&(_, &known)| known == id)
            .map(|(&key, _)| key)
    }

    /// An identifier no listed window has, after the last one given; never 0.
    fn fresh(&mut self, kept: &HashMap<u64, u32>) -> u32 {
        loop {
            self.last = self.last.wrapping_add(1).max(1);
            let taken = |map: &HashMap<u64, u32>| map.values().any(|&v| v == self.last);
            if !taken(&self.by_key) && !taken(kept) {
                return self.last;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_keeps_its_identifier_while_it_is_listed() {
        let mut ids = Ids::default();
        assert_eq!(ids.assign(&[0xa0, 0xb0]), [1, 2]);
        assert_eq!(ids.assign(&[0xb0, 0xc0, 0xa0]), [2, 3, 1]);
        assert_eq!(ids.key(3), Some(0xc0));
        // Closed: forgotten, its identifier not given to the next window.
        assert_eq!(ids.assign(&[0xa0, 0xd0]), [1, 4]);
        assert_eq!(ids.key(2), None);
        assert_eq!(ids.key(99), None);
        // A key listed twice keeps one identifier.
        assert_eq!(ids.assign(&[0xe0, 0xe0]), [5, 5]);
    }

    #[test]
    fn identifiers_wrap_around_without_zero_or_one_in_use() {
        let mut ids = Ids {
            by_key: HashMap::from([(7, 1)]),
            last: u32::MAX - 1,
        };
        assert_eq!(ids.assign(&[7, 8, 9]), [1, u32::MAX, 2]);
    }
}
