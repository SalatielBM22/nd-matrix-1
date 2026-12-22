//! Per-parameter tracking of the `Levels` group (D328).
//!
//! A program stores seven layer levels no host default matches (A:11 organ 0.299, piano A 0.992,
//! piano B 0.425). Arming the whole group on the first host move wrote all seven from the host
//! defaults, so one knob turned the organ up and the pianos down. The group still arms as a whole
//! (the project state and the panel keep working), but the sync reads which parameters moved.

use super::overrides::ALL_OVERRIDES;
use super::{Entry, Group, ProgramHold};
use std::sync::atomic::Ordering::Relaxed;

impl ProgramHold {
    /// `Levels` parameters the host moved since the load (bits of `level_bit`), or `None` when the
    /// program does not hold the group and the sync writes every level from the host.
    pub fn levels_moved(&self) -> Option<u32> {
        if self.held.load(Relaxed) & Group::Levels.bit() == 0 {
            return None;
        }
        Some(self.moved.load(Relaxed) & !ALL_OVERRIDES)
    }

    /// [`Self::hold`] for a load that writes only the layer levels in `written` (engine layer
    /// mask): the levels the host drove before, outside it, stay the host's.
    pub fn hold_keeping_levels(&self, mask: u32, written: u32) {
        let before = self
            .levels_moved()
            .unwrap_or(super::LEVEL_MASTER | super::LEVEL_COMPRESSOR | super::LEVEL_LAYERS);
        self.hold(mask);
        let keep = before & !(written << super::level_layer_bit(0).trailing_zeros());
        if self.table.get().is_some() && keep != 0 {
            self.moved.fetch_or(keep, Relaxed);
            self.armed.fetch_or(Group::Levels.bit(), Relaxed);
        }
    }

    /// The master level (plain) the engine levels already carry; `fallback` before the first load.
    pub fn master_seen(&self, fallback: f32) -> f32 {
        let bits = self.master_seen.load(Relaxed);
        if bits == 0 {
            fallback
        } else {
            f32::from_bits(bits)
        }
    }

    pub fn set_master_seen(&self, plain: f32) {
        self.master_seen.store(plain.to_bits(), Relaxed);
    }

    /// The panel shows the program's value of `id`: its group is held and, for a level or a layer
    /// override, that very parameter has not moved.
    pub fn owned_by_program_param(&self, id: &str, group: Group) -> bool {
        if super::override_bit(id) != 0 {
            return !self.override_applies(id, group);
        }
        let bit = super::level_bit(id);
        if bit == 0 || group != Group::Levels {
            return self.owned_by_program(group);
        }
        self.held.load(Relaxed) & group.bit() != 0 && self.moved.load(Relaxed) & bit == 0
    }

    /// A load of the group: nothing moved yet, the master baseline is its current value.
    pub(super) fn reset_levels(&self, table: &[Entry]) {
        self.moved.fetch_and(ALL_OVERRIDES, Relaxed);
        let master = table.iter().find(|e| e.moved_bit == super::LEVEL_MASTER);
        let plain = master.map_or(0.0, |e| {
            // SAFETY: see `Entry`.
            unsafe { e.ptr.preview_plain(self.read(e)) }
        });
        self.master_seen.store(plain.to_bits(), Relaxed);
    }

    /// A restored project armed the groups in `mask` (D264) without telling which level or layer
    /// override it edited: count every one whose host value differs from its default as moved, so
    /// the restored edits win and the untouched ones keep the program's values.
    pub(super) fn arm_restored(&self, mask: u32) {
        let Some(table) = self.table.get() else {
            return;
        };
        let mut moved = 0;
        for e in table
            .iter()
            .filter(|e| e.moved_bit != 0 && mask & e.group.bit() != 0)
        {
            // SAFETY: see `Entry`.
            let default = unsafe { e.ptr.default_normalized_value() };
            if self.read(e).to_bits() != default.to_bits() {
                moved |= e.moved_bit;
            }
        }
        self.moved.fetch_or(moved, Relaxed);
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
    fn a_new_load_and_a_release_clear_the_moved() {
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
    fn a_restored_arm_counts_the_levels_off_their_default_as_moved() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        let default = h
            .table
            .get()
            .unwrap()
            .iter()
            .find(|e| e.moved_bit == level_layer_bit(2))
            .map(|e| unsafe { e.ptr.default_normalized_value() });
        h.set_test_value("organ_b_level", 0.123);
        h.set_test_value("piano_a_level", default.unwrap());
        h.arm(Group::Levels.bit());
        assert_eq!(h.levels_moved(), Some(level_layer_bit(1)));
        assert!(h.runs(Group::Levels));
    }
}
