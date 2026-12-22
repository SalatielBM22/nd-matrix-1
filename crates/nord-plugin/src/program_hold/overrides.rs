//! Per-parameter tracking of the layer override parameters (D1187).
//!
//! `pianox_type/timbre/touch/neutral_{n}` and `organy_model_{n}` replace a value the program or
//! preset stored. A host value left over from before a load must not come back when its group arms
//! through another parameter, so each one applies only once it moved, or was written by the editor,
//! since that load.

use super::{Group, ProgramHold};
use std::sync::atomic::Ordering::Relaxed;

/// First moved-mask bit of the override parameters; the `Levels` bits sit below it (D328).
const FIRST: u32 = 16;
/// Every override bit.
pub(super) const ALL_OVERRIDES: u32 = u32::MAX << FIRST;

/// Override families, two layers each.
const FAMILIES: [&str; 5] = [
    "pianox_type",
    "pianox_timbre",
    "pianox_touch",
    "pianox_neutral",
    "organy_model",
];

/// Moved-mask bit of an override parameter id, `0` for every other id.
pub fn override_bit(id: &str) -> u32 {
    let Some((family, layer)) = id.rsplit_once('_') else {
        return 0;
    };
    let layer = match layer {
        "1" => 0,
        "2" => 1,
        _ => return 0,
    };
    FAMILIES
        .iter()
        .position(|f| *f == family)
        .map_or(0, |i| 1 << (FIRST + 2 * i as u32 + layer))
}

impl ProgramHold {
    /// The block sync writes the override `id` of `group`: no load holds the group, or the
    /// parameter moved since it did. Atomic loads only.
    pub fn override_applies(&self, id: &str, group: Group) -> bool {
        self.held.load(Relaxed) & group.bit() == 0
            || self.moved.load(Relaxed) & override_bit(id) != 0
    }

    /// The editor wrote `id`: arms its group and, for an override, counts it as moved even when
    /// the value equals the one left over from before the load.
    pub fn arm_written(&self, id: &str, group: Group) {
        let held = self.held.load(Relaxed) & group.bit();
        if held != 0 {
            self.moved.fetch_or(override_bit(id), Relaxed);
            self.armed.fetch_or(held, Relaxed);
        }
    }

    /// Forgets the moved overrides of the groups in `mask` (a load or a release).
    pub(super) fn reset_overrides(&self, mask: u32) {
        let Some(table) = self.table.get() else {
            return;
        };
        let bits = table
            .iter()
            .filter(|e| mask & e.group.bit() != 0)
            .fold(0, |bits, e| bits | (e.moved_bit & ALL_OVERRIDES));
        self.moved.fetch_and(!bits, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Stage4Params;
    use std::sync::Arc;

    fn loaded() -> Arc<Stage4Params> {
        let p = Arc::new(Stage4Params::default());
        p.program_hold.bind(&p);
        p.program_hold.hold(Group::PROGRAM);
        p
    }

    #[test]
    fn every_override_parameter_has_its_own_bit() {
        use nih_plug::prelude::Params;
        let ids = Stage4Params::default().param_map();
        let bits: Vec<u32> = ids
            .iter()
            .map(|(id, _, _)| override_bit(id))
            .filter(|b| *b != 0)
            .collect();
        assert_eq!(bits.len(), 2 * FAMILIES.len());
        assert_eq!(bits.iter().fold(0, |a, b| a | b).count_ones(), 10);
    }

    #[test]
    fn a_left_over_override_stays_out_when_another_parameter_arms_the_group() {
        let p = loaded();
        let h = &p.program_hold;
        h.set_test_value("pianox_dyn_comp_1", 1.0);
        h.observe();
        assert!(h.runs(Group::PianoLayers));
        assert!(!h.override_applies("pianox_type_1", Group::PianoLayers));
        assert!(h.owned_by_program_param("pianox_type_1", Group::PianoLayers));
        h.set_test_value("pianox_type_1", 1.0);
        h.observe();
        assert!(h.override_applies("pianox_type_1", Group::PianoLayers));
        assert!(!h.override_applies("pianox_type_2", Group::PianoLayers));
    }

    #[test]
    fn an_editor_write_counts_and_a_new_load_forgets_it() {
        let p = loaded();
        let h = &p.program_hold;
        h.arm_written("organy_model_1", Group::OrganExtra);
        assert!(h.override_applies("organy_model_1", Group::OrganExtra));
        h.hold(Group::PROGRAM);
        assert!(!h.override_applies("organy_model_1", Group::OrganExtra));
        h.release(Group::PROGRAM);
        assert!(h.override_applies("organy_model_1", Group::OrganExtra));
    }

    #[test]
    fn a_restored_arm_counts_the_overrides_off_their_default() {
        let p = loaded();
        let h = &p.program_hold;
        h.set_test_value("pianox_type_2", 1.0);
        h.arm(Group::PianoLayers.bit());
        assert!(h.override_applies("pianox_type_2", Group::PianoLayers));
        assert!(!h.override_applies("pianox_type_1", Group::PianoLayers));
    }
}
