//! Who owns the engine per parameter group after a program load: the program or the host (D218).
//!
//! `Stage4Params::sync_to_engine` runs every block and writes every host parameter into the engine,
//! so a loaded `.ns4p` would be erased within one block (the layer enables, levels, drawbars,
//! effects ... all come back as the host defaults). D169 solved this for piano Touch and Mod 2 only.
//! This module generalises it to whole parameter groups:
//!
//! * A program (or firmware option) load **holds** the groups it set: the block sync skips them,
//!   so the engine keeps the program's values, including the ones no host parameter can express.
//! * Each block [`ProgramHold::observe`] compares every held parameter with the value it had at
//!   the load. A parameter that moved (the user touched a control, the host automated it) is the
//!   host's again and **arms** its group: the group's sync runs and writes the fields of the moved
//!   parameters only (`gate.rs`), the rest stays the program's.
//! * A new load holds the groups again and takes the current host values as the new baseline.
//!
//! Before the first load nothing is held, so an untouched or restored session behaves exactly as
//! it did before (old sessions render bit-identically).
//!
//! Real-time safety: the parameter table is built once on the GUI / init thread ([`ProgramHold::bind`],
//! one allocation); after that `hold` / `observe` / `runs` are relaxed atomics over a fixed slice.

use crate::params::Stage4Params;
use nih_plug::prelude::{ParamPtr, Params};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

mod gate;
mod group;
mod levels;
mod restore;
pub use gate::{Driven, Gate};
pub use group::{group_of, level_bit, Group};
pub use group::{level_layer_bit, LEVEL_COMPRESSOR, LEVEL_LAYERS, LEVEL_MASTER};
pub use restore::{MasterRef, MovedHandle};

/// One tracked host parameter.
struct Entry {
    id: String,
    ptr: ParamPtr,
    /// Address of the parameter, the order of the table.
    key: usize,
    /// The host drives this parameter although its group is held.
    moved: AtomicBool,
    /// A restored project had it moved.
    restore: AtomicBool,
    group: Group,
    /// Bit in `moved_levels` for a `Levels` parameter, else 0 (D328).
    level: u32,
    /// Normalized value (bits) at the last load of its group.
    baseline: AtomicU32,
}

// SAFETY: `ptr` points into the `Stage4Params` that owns this table (see `ProgramHold::bind`), is
// only read through atomic loads (`unmodulated_normalized_value`), and the table is dropped with
// the params, so it never outlives its targets.
unsafe impl Send for Entry {}
unsafe impl Sync for Entry {}

/// Per-group program ownership, see the module docs.
#[derive(Default)]
pub struct ProgramHold {
    /// Groups the program owns (bit per [`Group`]).
    held: AtomicU32,
    /// Held groups whose parameters moved since the load: the host writes them again.
    armed: Arc<AtomicU32>,
    /// `Levels` parameters (bits of `level_bit`) moved since the load. The group arms as a whole
    /// (for the project state), but the sync writes only these, so one moved knob leaves the
    /// program's other levels alone (D328).
    moved_levels: AtomicU32,
    /// Master level (plain, bits) each engine level already carries, for the ratio of a master
    /// move.
    master_seen: [AtomicU32; restore::LAYERS],
    moved: MovedHandle,
    /// Set while a fresh engine is filled: every parameter drives it.
    bypass: AtomicBool,
    /// Host values the tests set: the NIH-plug parameter setters are crate-private.
    #[cfg(test)]
    test_values: std::sync::Mutex<std::collections::HashMap<String, f32>>,
}

impl ProgramHold {
    /// Builds the parameter table. Call once, after `params` reached its final address (inside
    /// its `Arc`) and off the audio thread. Before this, [`Self::hold`] holds nothing, so a
    /// `Stage4Params` used on its own (unit tests) syncs everything as before.
    pub fn bind(&self, params: &Stage4Params) {
        let mut entries: Vec<Entry> = params
            .param_map()
            .into_iter()
            .filter_map(|(id, ptr, _)| {
                let group = group_of(&id)?;
                Some(Entry {
                    id: id.clone(),
                    ptr,
                    key: gate::key(ptr),
                    moved: AtomicBool::new(false),
                    restore: AtomicBool::new(false),
                    group,
                    level: level_bit(&id),
                    // SAFETY: `ptr` was just taken from `params`, which is alive and borrowed.
                    baseline: AtomicU32::new(
                        unsafe { ptr.unmodulated_normalized_value() }.to_bits(),
                    ),
                })
            })
            .collect();
        entries.sort_unstable_by_key(|e| e.key);
        let _ = self.moved.table.set(entries.into_boxed_slice());
    }

    /// Current normalized value of a tracked parameter.
    fn read(&self, e: &Entry) -> f32 {
        #[cfg(test)]
        if let Some(v) = self.test_values.lock().unwrap().get(&e.id) {
            return *v;
        }
        // SAFETY: see `Entry`.
        unsafe { e.ptr.unmodulated_normalized_value() }
    }

    /// Pretends the host moved parameter `id` to `normalized` (tests only).
    #[cfg(test)]
    pub(crate) fn set_test_value(&self, id: &str, normalized: f32) {
        self.test_values
            .lock()
            .unwrap()
            .insert(id.into(), normalized);
    }

    /// `true` once [`Self::bind`] ran.
    pub fn is_bound(&self) -> bool {
        self.moved.table.get().is_some()
    }

    /// The program (or firmware options) just set the groups in `mask`: hold them, and measure
    /// later host moves against the values the parameters have now. No effect when unbound.
    pub fn hold(&self, mask: u32) {
        let Some(table) = self.moved.table.get() else {
            return;
        };
        for e in table.iter().filter(|e| mask & e.group.bit() != 0) {
            e.baseline.store(self.read(e).to_bits(), Relaxed);
            e.moved.store(false, Relaxed);
        }
        self.armed.fetch_and(!mask, Relaxed);
        self.held.fetch_or(mask, Relaxed);
        if mask & Group::Levels.bit() != 0 {
            self.reset_levels(table);
        }
    }

    /// Arms every held group with a parameter that moved since its load. Call once per block
    /// before the sync.
    pub fn observe(&self) {
        let held = self.held.load(Relaxed);
        let Some(table) = self.moved.table.get().filter(|_| held != 0) else {
            return;
        };
        let mut armed = self.armed.load(Relaxed);
        let mut moved_levels = self.moved_levels.load(Relaxed);
        for e in table {
            let bit = e.group.bit();
            if held & bit == 0 || e.moved.load(Relaxed) {
                continue;
            }
            if self.read(e).to_bits() != e.baseline.load(Relaxed) {
                e.moved.store(true, Relaxed);
                armed |= bit;
                moved_levels |= e.level;
            }
        }
        self.moved_levels.store(moved_levels, Relaxed);
        self.armed.store(armed, Relaxed);
    }

    /// The block sync writes `group` from the host parameters (not held, armed, or a pass over
    /// a fresh engine, [`Self::unheld`]).
    pub fn runs(&self, group: Group) -> bool {
        let bit = group.bit();
        self.bypass.load(Relaxed)
            || self.held.load(Relaxed) & bit == 0
            || self.armed.load(Relaxed) & bit != 0
    }

    /// Groups the block sync writes right now (bit per [`Group`]), after taking in the host moves.
    pub fn running(&self) -> u32 {
        self.observe();
        !self.held.load(Relaxed) | self.armed.load(Relaxed)
    }

    /// The program owns `group` right now (held and not armed): the panel shows the program's
    /// values for it instead of the host parameters.
    pub fn owned_by_program(&self, group: Group) -> bool {
        !self.runs(group)
    }

    /// The armed mask, shared with the project state (`library_state.rs`) so a save sees the edits.
    pub fn armed_handle(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.armed)
    }

    /// The moved flags, shared with the project state.
    pub fn moved_handle(&self) -> MovedHandle {
        self.moved.clone()
    }

    /// Releases the groups in `mask`: the host parameters drive them again from the next sync.
    pub fn release(&self, mask: u32) {
        self.held.fetch_and(!mask, Relaxed);
        self.armed.fetch_and(!mask, Relaxed);
        self.forget(mask);
        if mask & Group::Levels.bit() != 0 {
            self.moved_levels.store(0, Relaxed);
        }
    }

    /// Releases every group (tests, and the plugin when the program is cleared).
    pub fn release_all(&self) {
        self.held.store(0, Relaxed);
        self.armed.store(0, Relaxed);
        self.moved_levels.store(0, Relaxed);
        self.forget(u32::MAX);
    }

    fn forget(&self, mask: u32) {
        let table = self.moved.table.get().into_iter().flat_map(|t| t.iter());
        for e in table.filter(|e| mask & e.group.bit() != 0) {
            e.moved.store(false, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::group::ALL;
    use super::*;
    use std::sync::Arc;

    fn bound() -> Arc<Stage4Params> {
        let p = Arc::new(Stage4Params::default());
        p.program_hold.bind(&p);
        p
    }

    #[test]
    fn arm_after_a_load_restores_the_hosts_edits_but_only_for_held_groups() {
        let p = bound();
        p.program_hold.hold(Group::PROGRAM);
        assert!(p.program_hold.owned_by_program(Group::Synth));
        p.program_hold.arm(Group::Synth.bit() | Group::Live.bit());
        assert!(p.program_hold.runs(Group::Synth), "the edit wins again");
        assert!(
            p.program_hold.owned_by_program(Group::Organ),
            "others stay the program's"
        );
        assert_eq!(
            p.program_hold.armed_handle().load(Relaxed),
            Group::Synth.bit()
        );
    }

    #[test]
    fn nothing_is_held_before_a_load_and_an_unbound_hold_holds_nothing() {
        let p = bound();
        assert_eq!(Group::PROGRAM & !ALL, 0);
        assert!(p.program_hold.runs(Group::Organ));
        let unbound = ProgramHold::default();
        unbound.hold(Group::PROGRAM);
        assert!(unbound.runs(Group::Organ), "no table: nothing can be held");
    }

    #[test]
    fn a_load_holds_the_groups_and_a_moved_parameter_arms_only_its_group() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        h.observe();
        assert!(h.owned_by_program(Group::Organ) && h.owned_by_program(Group::LayerFx));
        assert!(h.runs(Group::Live), "the transport is never held");

        // A host move of a drawbar: the Organ group is the host's again, the rest stays held.
        h.set_test_value("drawbar_1_16", 0.0);
        h.observe();
        assert!(h.runs(Group::Organ));
        assert!(h.owned_by_program(Group::Synth) && h.owned_by_program(Group::Levels));
    }

    #[test]
    fn a_new_load_holds_again_and_takes_the_current_values_as_baseline() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        h.set_test_value("synth_attack", 0.9);
        h.observe();
        assert!(h.runs(Group::Synth));
        h.hold(Group::PROGRAM);
        h.observe();
        assert!(
            h.owned_by_program(Group::Synth),
            "the new baseline is the moved value"
        );
    }

    #[test]
    fn a_firmware_hold_leaves_the_program_groups_alone() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::FIRMWARE);
        assert!(h.owned_by_program(Group::Firmware));
        assert!(h.runs(Group::Organ));
        h.release_all();
        assert!(h.runs(Group::Firmware));
    }

    #[test]
    fn releasing_the_program_groups_keeps_the_firmware_hold() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM | Group::FIRMWARE);
        assert!(h.owned_by_program(Group::Synth) && h.owned_by_program(Group::Firmware));
        h.release(Group::PROGRAM);
        assert!(
            h.runs(Group::Synth),
            "program groups run from the host again"
        );
        assert!(h.owned_by_program(Group::Firmware), "firmware stays held");
    }

    #[test]
    fn rack_power_does_not_release_the_program_owned_fx_extra_group() {
        let p = bound();
        let h = &p.program_hold;
        h.hold(Group::PROGRAM);
        h.observe();
        assert!(h.owned_by_program(Group::LayerFxExtra));
        // The host switches a rack off: that is a bypass, not an edit of the program's FX extras.
        h.set_test_value("fxx_rack_on_3", 0.0);
        h.observe();
        assert!(
            h.owned_by_program(Group::LayerFxExtra),
            "rack power released the loaded FX-extra settings"
        );
    }
}
