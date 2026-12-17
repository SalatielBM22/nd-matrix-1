//! The program banks of the base backup as the user is rearranging them.
//!
//! A [`Plan`] starts as a copy of the base backup's slots and records every placement, move,
//! rename and clear in memory; nothing touches a file until `save::save` writes a new backup.

use crate::library::Library;
use crate::{BANKS, PER_BANK};
use std::collections::BTreeMap;

/// `(bank, location)`: bank `0..8` (`A..H`), location `0..64`.
pub type SlotId = (u16, u16);

/// What a slot holds: program `entry` of library `lib` (an index into the open libraries),
/// stored under `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub lib: usize,
    pub entry: String,
}

/// The banks of the base backup with pending changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Index of the base backup in the open libraries.
    pub base: usize,
    original: BTreeMap<SlotId, Slot>,
    slots: BTreeMap<SlotId, Slot>,
}

impl Plan {
    /// The slots of `lib` (open as library number `base`). A program outside `A..H` / `0..63`,
    /// or a second program on an occupied slot, is not shown (the instrument cannot hold it).
    pub fn new(base: usize, lib: &Library) -> Self {
        let mut slots = BTreeMap::new();
        for p in &lib.programs {
            if p.bank < BANKS && p.loc < PER_BANK {
                slots.entry((p.bank, p.loc)).or_insert_with(|| Slot {
                    name: p.name.clone(),
                    lib: base,
                    entry: p.entry.clone(),
                });
            }
        }
        Self {
            base,
            original: slots.clone(),
            slots,
        }
    }

    /// Content of `slot`.
    pub fn get(&self, slot: SlotId) -> Option<&Slot> {
        self.slots.get(&slot)
    }

    /// Puts program `entry` of library `lib` into `slot` as `name`, replacing what was there.
    pub fn place(&mut self, slot: SlotId, lib: usize, entry: &str, name: &str) {
        if !valid(slot) {
            return;
        }
        self.slots.insert(
            slot,
            Slot {
                name: name.to_string(),
                lib,
                entry: entry.to_string(),
            },
        );
    }

    /// Empties `slot`.
    pub fn clear(&mut self, slot: SlotId) {
        self.slots.remove(&slot);
    }

    /// Renames the program in `slot`; `false` when the slot is empty or the name is blank.
    pub fn rename(&mut self, slot: SlotId, name: &str) -> bool {
        let name = name.trim();
        match self.slots.get_mut(&slot) {
            Some(s) if !name.is_empty() => {
                s.name = name.to_string();
                true
            }
            _ => false,
        }
    }

    /// Exchanges two slots (a move when one of them is empty).
    pub fn swap(&mut self, a: SlotId, b: SlotId) {
        if a == b || !valid(a) || !valid(b) {
            return;
        }
        let sa = self.slots.remove(&a);
        let sb = self.slots.remove(&b);
        if let Some(s) = sa {
            self.slots.insert(b, s);
        }
        if let Some(s) = sb {
            self.slots.insert(a, s);
        }
    }

    /// First empty slot at or after `from`, in bank order.
    pub fn first_free(&self, from: SlotId) -> Option<SlotId> {
        let start = from.0 * PER_BANK + from.1;
        (start..BANKS * PER_BANK)
            .map(|i| (i / PER_BANK, i % PER_BANK))
            .find(|s| !self.slots.contains_key(s))
    }

    /// Slots whose content differs from the base backup, with their new content
    /// (`None` = emptied).
    pub fn changes(&self) -> Vec<(SlotId, Option<&Slot>)> {
        let mut keys: Vec<SlotId> = self
            .original
            .keys()
            .chain(self.slots.keys())
            .copied()
            .collect();
        keys.sort_unstable();
        keys.dedup();
        keys.into_iter()
            .filter(|k| self.original.get(k) != self.slots.get(k))
            .map(|k| (k, self.slots.get(&k)))
            .collect()
    }

    /// `true` when there is something to save.
    pub fn is_dirty(&self) -> bool {
        self.original != self.slots
    }

    /// Number of programs in the banks.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// `true` when every slot is empty.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Forget the changes (after a save the new file is the base).
    pub fn mark_saved(&mut self) {
        self.original = self.slots.clone();
    }

    /// Rebase this plan onto a newly written base library `new_base` produced from `written`.
    ///
    /// Slots that still match `written` become clean (pointing into `new_base`); any edits made
    /// after `written` was snapshotted are preserved and remain dirty.
    pub fn rebase_on_saved(&mut self, written: &Plan, new_base: &Library) {
        let fresh = Plan::new(self.base, new_base);
        let mut next_slots = BTreeMap::new();
        let mut keys: Vec<SlotId> = self
            .slots
            .keys()
            .chain(written.slots.keys())
            .chain(fresh.slots.keys())
            .copied()
            .collect();
        keys.sort_unstable();
        keys.dedup();
        for k in keys {
            if self.slots.get(&k) == written.slots.get(&k) {
                if let Some(s) = fresh.slots.get(&k) {
                    next_slots.insert(k, s.clone());
                }
            } else if let Some(s) = self.slots.get(&k) {
                next_slots.insert(k, s.clone());
            }
        }
        self.original = fresh.slots;
        self.slots = next_slots;
    }
}

fn valid((bank, loc): SlotId) -> bool {
    bank < BANKS && loc < PER_BANK
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::base;

    #[test]
    fn a_new_plan_mirrors_the_backup_and_has_no_changes() {
        let plan = Plan::new(0, &base());
        assert_eq!(plan.len(), 2);
        assert_eq!(plan.get((0, 0)).unwrap().name, "Warm");
        assert_eq!(
            plan.get((0, 1)).unwrap().entry,
            "Program/Bank A/Bright.ns4p"
        );
        assert!(!plan.is_dirty());
        assert!(plan.changes().is_empty());
    }

    #[test]
    fn place_rename_swap_and_clear_are_reported_as_changes() {
        let mut plan = Plan::new(0, &base());
        plan.place((6, 0), 1, "Program/Bank G/Lo-Fi.ns4p", "Lo-Fi");
        assert!(plan.rename((0, 1), "  Bright 2 "));
        assert!(!plan.rename((0, 9), "x"), "empty slot");
        assert!(!plan.rename((0, 0), "   "), "blank name");
        plan.swap((0, 0), (0, 5)); // move Warm to A:16
        let changed: Vec<SlotId> = plan.changes().iter().map(|(s, _)| *s).collect();
        assert_eq!(changed, vec![(0, 0), (0, 1), (0, 5), (6, 0)]);
        assert!(plan.get((0, 0)).is_none());
        assert_eq!(plan.get((0, 5)).unwrap().name, "Warm");
        assert_eq!(plan.get((0, 1)).unwrap().name, "Bright 2");

        plan.clear((6, 0));
        assert!(plan.changes().iter().all(|(s, _)| *s != (6, 0)));
        plan.swap((0, 5), (0, 0)); // back
        assert_eq!(plan.changes().len(), 1, "only the rename is left");
        plan.mark_saved();
        assert!(!plan.is_dirty());
    }

    #[test]
    fn out_of_range_slots_are_ignored_and_free_slots_are_found_in_order() {
        let mut plan = Plan::new(0, &base());
        plan.place((8, 0), 1, "x", "x");
        plan.place((0, 64), 1, "x", "x");
        plan.swap((0, 0), (9, 9));
        assert_eq!(plan.len(), 2);
        assert_eq!(plan.first_free((0, 0)), Some((0, 2)));
        assert_eq!(plan.first_free((7, 63)), Some((7, 63)));
        plan.place((7, 63), 1, "x", "x");
        assert_eq!(plan.first_free((7, 63)), None);
        assert!(!plan.is_empty());
    }
}
