//! Optional census of the stores a boot makes to chosen register windows (measurement only).
//!
//! The harness maps every device page as plain memory, so a register keeps the last value stored.
//! [`RegTrace`] additionally keeps every distinct `(address, pc, value)` with its count, so a tool
//! can say which clock, timer and divider registers the firmware really programs (and which it
//! never touches). It is off by default (`SysBus::trace` is `None`), changes no guest state and
//! costs nothing on the hot path: the watched pages only get the `HOOK_W` flag the device models
//! already use, and the store handler is the existing `#[cold]` one.

use std::collections::BTreeMap;

/// Most distinct `(address, pc, value)` entries kept; later new ones only count in
/// [`RegTrace::dropped`].
pub const TRACE_CAP: usize = 1 << 16;

/// Distinct stores to the watched windows, ordered by address, then pc, then value.
#[derive(Clone, Debug, Default)]
pub struct RegTrace {
    /// `[lo, hi)` windows being watched.
    pub windows: Vec<(u32, u32)>,
    /// `(address, pc, value)` to the number of stores.
    pub stores: BTreeMap<(u32, u32, u32), u64>,
    /// Stores whose key did not fit under [`TRACE_CAP`].
    pub dropped: u64,
}

impl RegTrace {
    /// True when `addr` lies in a watched window.
    pub fn watches(&self, addr: u32) -> bool {
        self.windows
            .iter()
            .any(|(lo, hi)| (*lo..*hi).contains(&addr))
    }

    /// Records one store (called from the bus store handler).
    pub fn record(&mut self, addr: u32, pc: u32, value: u32) {
        if !self.watches(addr) {
            return;
        }
        let key = (addr, pc, value);
        if let Some(n) = self.stores.get_mut(&key) {
            *n += 1;
        } else if self.stores.len() < TRACE_CAP {
            self.stores.insert(key, 1);
        } else {
            self.dropped += 1;
        }
    }

    /// Stores to the window `[lo, hi)`, all values counted.
    pub fn count_in(&self, lo: u32, hi: u32) -> u64 {
        self.stores
            .range((lo, 0, 0)..(hi, 0, 0))
            .map(|(_, n)| *n)
            .sum()
    }

    /// Distinct values stored to `addr`, in `(pc, value)` order of first key.
    pub fn values_at(&self, addr: u32) -> Vec<(u32, u32, u64)> {
        self.stores
            .range((addr, 0, 0)..=(addr, u32::MAX, u32::MAX))
            .map(|((_, pc, v), n)| (*pc, *v, *n))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Bus;
    use crate::machine::sysbus::SysBus;

    #[test]
    fn records_distinct_stores_in_the_window_and_counts_repeats() {
        let mut t = RegTrace {
            windows: vec![(0x01C1_1000, 0x01C1_2000)],
            ..Default::default()
        };
        t.record(0x01C1_1110, 0xC000_0010, 5);
        t.record(0x01C1_1110, 0xC000_0010, 5);
        t.record(0x01C1_1110, 0xC000_0020, 6);
        t.record(0x01C2_0000, 0xC000_0030, 1); // outside every window
        assert_eq!(t.stores.len(), 2);
        assert_eq!(t.count_in(0x01C1_1000, 0x01C1_2000), 3);
        assert_eq!(t.count_in(0x01C2_0000, 0x01C2_1000), 0);
        assert_eq!(
            t.values_at(0x01C1_1110),
            vec![(0xC000_0010, 5, 2), (0xC000_0020, 6, 1)]
        );
    }

    #[test]
    fn the_cap_drops_new_keys_but_keeps_counting_known_ones() {
        let mut t = RegTrace {
            windows: vec![(0, u32::MAX)],
            ..Default::default()
        };
        for i in 0..TRACE_CAP as u32 {
            t.record(i, 0, 0);
        }
        t.record(TRACE_CAP as u32, 0, 0);
        t.record(0, 0, 0);
        assert_eq!((t.stores.len(), t.dropped), (TRACE_CAP, 1));
        assert_eq!(t.stores[&(0, 0, 0)], 2);
    }

    #[test]
    fn the_bus_feeds_the_trace_from_flagged_pages_only() {
        let mut b = SysBus::new();
        b.mem.map(0x01C1_1000, 0x1000);
        b.mem.map(0x01C2_0000, 0x1000);
        b.watch_registers(&[(0x01C1_1000, 0x01C1_2000)]);
        b.pc = 0xC000_0100;
        b.write32(0x01C1_1114, 0xAB);
        b.write32(0x01C2_0018, 0xCD); // not watched
        let t = b.trace.as_ref().unwrap();
        assert_eq!(t.values_at(0x01C1_1114), vec![(0xC000_0100, 0xAB, 1)]);
        assert_eq!(t.count_in(0, u32::MAX), 1);
        // the guest still sees the stored word
        assert_eq!(b.mem.read32(0x01C1_1114), 0xAB);
    }
}
