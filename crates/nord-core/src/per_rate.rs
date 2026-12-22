//! Immutable tables that depend only on a sample rate, built once per process and shared (D478).
//!
//! Only constructors call [`PerRate::get`]. It takes no lock once a key is stored, so a
//! constructor that asks for a rate the engine already runs at never waits.

use std::sync::{Arc, OnceLock};

/// Distinct keys kept per cache. Hosts use a handful of rates; later ones are built uncached.
///
/// ASSUMED bound, not a hardware value: it only limits the memory of a rate sweep.
const SLOTS: usize = 8;

/// One table of type `T` per key, filled on first use and never evicted.
pub(crate) struct PerRate<T> {
    slots: [OnceLock<(u64, Arc<T>)>; SLOTS],
}

impl<T> PerRate<T> {
    pub(crate) const fn new() -> Self {
        Self {
            slots: [const { OnceLock::new() }; SLOTS],
        }
    }

    /// The table of `key` (the bits of the rate), from `build` the first time.
    pub(crate) fn get(&self, key: u64, build: impl Fn() -> T) -> Arc<T> {
        for slot in &self.slots {
            let (stored, table) = slot.get_or_init(|| (key, Arc::new(build())));
            if *stored == key {
                return Arc::clone(table);
            }
        }
        Arc::new(build())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_table_per_key_is_shared() {
        let cache = PerRate::<u64>::new();
        let a = cache.get(48_000, || 1);
        let b = cache.get(48_000, || 2);
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(*cache.get(96_000, || 3), 3);
        assert_eq!(*cache.get(48_000, || 4), 1);
    }

    #[test]
    fn keys_past_the_bound_are_built_each_time() {
        let cache = PerRate::<u64>::new();
        for key in 0..SLOTS as u64 {
            cache.get(key, || key);
        }
        let a = cache.get(1_000, || 5);
        let b = cache.get(1_000, || 5);
        assert_eq!((*a, *b), (5, 5));
        assert!(!Arc::ptr_eq(&a, &b));
    }

    #[test]
    fn concurrent_first_uses_get_the_same_table() {
        static CACHE: PerRate<u64> = PerRate::new();
        let tables: Vec<_> = (0..4)
            .map(|_| std::thread::spawn(|| CACHE.get(7, || 7)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect();
        assert!(tables.iter().all(|t| Arc::ptr_eq(t, &tables[0])));
    }
}
