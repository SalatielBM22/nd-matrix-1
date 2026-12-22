//! The moved parameters as the project stores them (`library_state.rs`): a restored project drives
//! exactly the controls the user had edited.

use super::{Entry, ProgramHold};
use std::collections::HashSet;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, OnceLock};

/// The part of the hold table a save reads and a restore writes. It touches only the ids and
/// flags, never the parameter pointers.
#[derive(Clone, Default)]
pub struct MovedHandle {
    pub(super) table: Arc<OnceLock<Box<[Entry]>>>,
    /// The restored project named its edited parameters (projects saved before TD-21 name only
    /// the groups).
    pub(super) exact: Arc<std::sync::atomic::AtomicBool>,
    scenes: Arc<std::sync::atomic::AtomicU32>,
}

impl MovedHandle {
    /// Which kept preset loads were made in Layer Scene II (bits of `saved_sound::preset_key`).
    pub fn preset_scenes(&self) -> u32 {
        self.scenes.load(Relaxed)
    }

    /// Lock-free: the audio thread notes each preset load.
    pub fn note_preset_scene(&self, key: u32, scene_2: bool) {
        if scene_2 {
            self.scenes.fetch_or(1 << key, Relaxed);
        } else {
            self.scenes.fetch_and(!(1 << key), Relaxed);
        }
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
    /// See [`MovedHandle::note_preset_scene`].
    pub fn note_preset_scene(&self, key: u32, scene_2: bool) {
        self.moved.note_preset_scene(key, scene_2);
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
        if !exact && mask & super::Group::Levels.bit() != 0 {
            self.arm_restored_levels();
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
