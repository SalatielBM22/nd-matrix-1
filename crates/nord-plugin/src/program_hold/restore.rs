//! The moved parameters as the project stores them (`library_state.rs`): a restored project drives
//! exactly the controls the user had edited.

use super::{Entry, ProgramHold};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

/// Layers with a level a load writes (`LayerId::ALL`).
pub(super) const LAYERS: usize = 7;

/// One master level per layer, as `f32` bits (0 = none).
pub type MasterRef = [u32; LAYERS];

/// The part of the hold table a save reads and a restore writes. It touches only the ids and
/// flags, never the parameter pointers.
#[derive(Clone, Default)]
pub struct MovedHandle {
    pub(super) table: Arc<OnceLock<Box<[Entry]>>>,
    /// The restored project named its edited parameters (projects saved before TD-21 name only
    /// the groups).
    pub(super) exact: Arc<std::sync::atomic::AtomicBool>,
    scene_2: Arc<std::sync::atomic::AtomicBool>,
    /// The master level at the load that last wrote each layer's level (a Preset Library load
    /// writes only its own), and the ones a restored project saved.
    master_ref: Arc<[AtomicU32; LAYERS]>,
    restored_master: Arc<[AtomicU32; LAYERS]>,
}

impl MovedHandle {
    pub fn master_ref(&self) -> MasterRef {
        std::array::from_fn(|i| self.master_ref[i].load(Relaxed))
    }

    pub(super) fn set_master_ref(&self, layer: usize, bits: u32) {
        if let Some(slot) = self.master_ref.get(layer) {
            slot.store(bits, Relaxed);
        }
    }

    /// The master levels a restored project was loaded at, for the next [`ProgramHold::arm`].
    pub fn restore_master(&self, saved: Option<MasterRef>) {
        let bits = saved.unwrap_or_default();
        for (slot, bits) in self.restored_master.iter().zip(bits) {
            slot.store(bits, Relaxed);
        }
    }

    pub(super) fn restored_master(&self) -> MasterRef {
        std::array::from_fn(|i| self.restored_master[i].load(Relaxed))
    }

    /// What a save records: the restored values while the restore waits, else the current ones.
    pub fn saved_master(&self, pending: bool) -> Option<MasterRef> {
        let restored = self.restored_master();
        let refs = if pending && restored != MasterRef::default() {
            restored
        } else {
            self.master_ref()
        };
        (refs != MasterRef::default()).then_some(refs)
    }

    /// The engine's Layer Scene as the audio thread last saw it: a preset load is saved with it.
    pub fn scene_2(&self) -> bool {
        self.scene_2.load(Relaxed)
    }

    /// Lock-free.
    pub fn note_scene(&self, scene_2: bool) {
        self.scene_2.store(scene_2, Relaxed);
    }

    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.table.get().into_iter().flat_map(|t| t.iter())
    }

    /// Ids the host drives now, plus, while a restore waits (`pending`), the restored ones.
    /// `None` when a waiting restore came from a project without them: saving an empty list
    /// would drop its edits.
    pub fn moved(&self, pending: bool) -> Option<Vec<String>> {
        let exact = self.exact.load(Relaxed);
        if pending && !exact {
            return None;
        }
        let mut ids: Vec<String> = self
            .entries()
            .filter(|e| e.moved.load(Relaxed) || (pending && e.restore.load(Relaxed)))
            .map(|e| e.id.clone())
            .collect();
        ids.sort_unstable();
        Some(ids)
    }

    /// The edits of a restored project, applied by the next [`ProgramHold::arm`].
    pub fn restore(&self, ids: Option<&[String]>) {
        self.exact.store(ids.is_some(), Relaxed);
        let ids: HashSet<&str> = ids.unwrap_or_default().iter().map(String::as_str).collect();
        for e in self.entries() {
            e.restore.store(ids.contains(e.id.as_str()), Relaxed);
        }
    }
}

impl ProgramHold {
    /// See [`MovedHandle::note_scene`].
    pub fn note_scene(&self, scene_2: bool) {
        self.moved.note_scene(scene_2);
    }

    /// Arms the held groups in `mask` again: a restored project's edits win over the program
    /// just loaded (D264). Call after [`Self::hold`]. Allocates nothing.
    pub fn arm(&self, mask: u32) {
        let mask = mask & self.held.load(Relaxed);
        self.armed.fetch_or(mask, Relaxed);
        let Some(table) = self.moved.table.get() else {
            return;
        };
        let exact = self.moved.exact.load(Relaxed);
        for e in table.iter().filter(|e| mask & e.group.bit() != 0) {
            // Without the names, the whole group, except `Levels` (D328, below).
            let moved = if exact {
                e.restore.load(Relaxed)
            } else {
                e.level == 0
            };
            if moved {
                e.moved.store(true, Relaxed);
                self.moved_levels.fetch_or(e.level, Relaxed);
            }
        }
        if mask & super::Group::Levels.bit() != 0 {
            if !exact {
                self.arm_restored_levels();
            }
            for (layer, bits) in self.moved.restored_master().into_iter().enumerate() {
                if bits != 0 {
                    self.moved.set_master_ref(layer, bits);
                    self.set_master_seen(layer, f32::from_bits(bits));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Gate, Group};
    use super::*;
    use crate::params::Stage4Params;

    fn bound() -> Arc<Stage4Params> {
        let p = Arc::new(Stage4Params::default());
        p.program_hold.bind(&p);
        p
    }

    #[test]
    fn saved_names_arm_only_those_parameters_and_old_projects_arm_the_group() {
        let a = bound();
        a.program_hold.hold(Group::PROGRAM);
        a.program_hold.set_test_value("drawbar_1_16", 0.0);
        a.program_hold.observe();
        let names = a.program_hold.moved_handle().moved(false).unwrap();
        assert_eq!(names, ["drawbar_1_16"]);

        let b = bound();
        b.program_hold.moved_handle().restore(Some(&names));
        assert_eq!(b.program_hold.moved_handle().moved(true), Some(names));
        b.program_hold.hold(Group::PROGRAM);
        b.program_hold.arm(Group::Organ.bit());
        let gate = Gate::new(&b.program_hold);
        assert!(gate.open(&b.drawbar_1_16));
        assert!(!gate.open(&b.drawbar_3_8));

        let old = bound();
        old.program_hold.moved_handle().restore(None);
        assert_eq!(old.program_hold.moved_handle().moved(true), None);
        old.program_hold.hold(Group::PROGRAM);
        old.program_hold.arm(Group::Organ.bit());
        assert!(Gate::new(&old.program_hold).open(&old.drawbar_3_8));
    }
}
