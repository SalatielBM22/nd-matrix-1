//! Per-parameter tracking of the `Levels` group (D328).
//!
//! A program stores seven layer levels no host default matches (A:11 organ 0.299, piano A 0.992,
//! piano B 0.425). Arming the whole group on the first host move wrote all seven from the host
//! defaults, so one knob turned the organ up and the pianos down. The group still arms as a whole
//! (the project state and the panel keep working), but the sync reads which parameters moved.

use super::restore::LAYERS;
use super::{Entry, Group, ProgramHold};
use std::sync::atomic::Ordering::Relaxed;

impl ProgramHold {
    /// `Levels` parameters the host moved since the load (bits of `level_bit`), or `None` when the
    /// program does not hold the group and the sync writes every level from the host.
    pub fn levels_moved(&self) -> Option<u32> {
        if self.held.load(Relaxed) & Group::Levels.bit() == 0 {
            return None;
        }
        Some(self.moved_levels.load(Relaxed))
    }

    /// [`Self::hold`] for a load that writes only the layer levels in `written` (engine layer
    /// mask): the levels the host drove before, outside it, stay the host's.
    pub fn hold_keeping_levels(&self, mask: u32, written: u32) {
        let before = self
            .levels_moved()
            .unwrap_or(super::LEVEL_MASTER | super::LEVEL_COMPRESSOR | super::LEVEL_LAYERS);
        let held = self.held.load(Relaxed) & Group::Levels.bit() != 0;
        let refs = self.moved.master_ref();
        let seen: [u32; LAYERS] = std::array::from_fn(|i| self.master_seen[i].load(Relaxed));
        self.hold(mask);
        // A level this load does not write still comes from the earlier one.
        for i in (0..LAYERS).filter(|i| held && written & (1 << i) == 0) {
            self.moved.set_master_ref(i, refs[i]);
            self.master_seen[i].store(seen[i], Relaxed);
        }
        let keep = before & !(written << super::level_layer_bit(0).trailing_zeros());
        if self.moved.table.get().is_some() && keep != 0 {
            self.moved_levels.store(keep, Relaxed);
            // Per parameter too: the project saves these, and the panel shows the host's value.
            let table = self.moved.table.get().into_iter().flat_map(|t| t.iter());
            for e in table.filter(|e| e.level & keep != 0) {
                e.moved.store(true, Relaxed);
            }
            self.armed.fetch_or(Group::Levels.bit(), Relaxed);
        }
    }

    /// The master level (plain) layer `layer`'s engine level already carries; `fallback` before
    /// the first load.
    pub fn master_seen(&self, layer: usize, fallback: f32) -> f32 {
        match self.master_seen.get(layer).map(|s| s.load(Relaxed)) {
            Some(bits) if bits != 0 => f32::from_bits(bits),
            _ => fallback,
        }
    }

    pub fn set_master_seen(&self, layer: usize, plain: f32) {
        if let Some(slot) = self.master_seen.get(layer) {
            slot.store(plain.to_bits(), Relaxed);
        }
    }

    /// The panel shows the program's value of `id`: its group is held and that very parameter
    /// has not moved.
    pub fn owned_by_program_param(&self, id: &str, group: Group) -> bool {
        let entry = self
            .moved
            .table
            .get()
            .and_then(|t| t.iter().find(|e| e.id == id));
        match entry {
            Some(e) => !self.drives(e.ptr),
            None => self.owned_by_program(group),
        }
    }

    /// A load of the group: nothing moved yet, the master baseline is its current value.
    pub(super) fn reset_levels(&self, table: &[Entry]) {
        self.moved_levels.store(0, Relaxed);
        let master = table.iter().find(|e| e.level == super::LEVEL_MASTER);
        let plain = master.map_or(0.0, |e| {
            // SAFETY: see `Entry`.
            unsafe { e.ptr.preview_plain(self.read(e)) }
        });
        for layer in 0..LAYERS {
            self.set_master_seen(layer, plain);
            self.moved.set_master_ref(layer, plain.to_bits());
        }
    }

    /// The loaded levels were just put back into a fresh engine: a moved master level scales
    /// them from the value it had at the load again.
    pub fn rewind_master(&self) {
        if self.held.load(Relaxed) & Group::Levels.bit() == 0 {
            return;
        }
        for (slot, bits) in self.master_seen.iter().zip(self.moved.master_ref()) {
            if bits != 0 {
                slot.store(bits, Relaxed);
            }
        }
    }

    /// A restored project armed the group (D264) without telling which level it edited: count
    /// every level whose host value differs from its default as moved, so the restored edits win
    /// and the untouched levels keep the program's values.
    pub(super) fn arm_restored_levels(&self) {
        let Some(table) = self.moved.table.get() else {
            return;
        };
        let mut moved = self.moved_levels.load(Relaxed);
        for e in table.iter().filter(|e| e.level != 0) {
            // SAFETY: see `Entry`.
            let default = unsafe { e.ptr.default_normalized_value() };
            if self.read(e).to_bits() != default.to_bits() {
                moved |= e.level;
            }
        }
        self.moved_levels.store(moved, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::sync::Arc;

    fn bound() -> Arc<Stage4Params> {
        let p = Arc::new(Stage4Params::default());
        p.program_hold.bind(&p);
        p
    }

    #[test]
    fn one_moved_level_marks_only_its_bit_while_the_group_arms() {
        let p = bound();
        let h = &p.program_hold;
        assert_eq!(h.levels_moved(), None, "nothing held before a load");
        h.hold(Group::PROGRAM);
        assert_eq!(h.levels_moved(), Some(0));
        h.set_test_value("organ_a_level", 0.9);
        h.observe();
        assert!(h.runs(Group::Levels));
        assert_eq!(h.levels_moved(), Some(level_layer_bit(0)));
        // A second knob adds its bit, the first stays (the group is already armed).
        h.set_test_value("piano_b_level", 0.9);
        h.observe();
        assert_eq!(
            h.levels_moved(),
            Some(level_layer_bit(0) | level_layer_bit(3))
        );
    }

    #[test]
    fn a_new_load_and_a_release_clear_the_moved_levels() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        h.set_test_value("synth_c_level", 0.1);
        h.observe();
        h.hold(Group::PROGRAM);
        assert_eq!(h.levels_moved(), Some(0), "the moved value is the baseline");
        h.set_test_value("synth_c_level", 0.2);
        h.observe();
        h.release(Group::PROGRAM);
        assert_eq!(h.levels_moved(), None);
    }

    #[test]
    fn the_panel_keeps_the_program_value_of_each_unmoved_level() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        h.set_test_value("organ_a_level", 0.9);
        h.observe();
        assert!(!h.owned_by_program_param("organ_a_level", Group::Levels));
        assert!(h.owned_by_program_param("piano_a_level", Group::Levels));
        assert!(
            h.owned_by_program_param("drawbar_1_16", Group::Organ),
            "other groups follow the group rule"
        );
    }

    #[test]
    fn a_level_kept_across_a_partial_load_is_saved_as_the_hosts() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        h.set_test_value("organ_a_level", 0.9);
        h.set_test_value("piano_a_level", 0.9);
        h.observe();
        h.hold_keeping_levels(Group::PROGRAM, 0b1);
        assert_eq!(h.moved_handle().moved(false).unwrap(), ["piano_a_level"]);
        assert!(!h.owned_by_program_param("piano_a_level", Group::Levels));
    }

    #[test]
    fn a_restored_arm_counts_the_levels_off_their_default_as_moved() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        let default = h
            .moved
            .table
            .get()
            .unwrap()
            .iter()
            .find(|e| e.level == level_layer_bit(2))
            .map(|e| unsafe { e.ptr.default_normalized_value() });
        h.set_test_value("organ_b_level", 0.123);
        h.set_test_value("piano_a_level", default.unwrap());
        h.arm(Group::Levels.bit());
        assert_eq!(h.levels_moved(), Some(level_layer_bit(1)));
        assert!(h.runs(Group::Levels));
    }
}
