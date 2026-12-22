//! The plugin's side of the library worker (`auto_library`): starting it, asking for the
//! `library_program` value, and waiting for the first program before the host's first block.

use crate::library_state::{self, LibraryStatus};
use crate::loader::LoadJob;
use crate::saved_sound::SavedSound;
use crate::{auto_library, library_select, NdMatrix1Plugin};
use std::path::PathBuf;
use std::sync::Arc;

/// How long `initialize` waits for the library program to be decoded (the host may render right
/// after it: a bounce). ASSUMED: above the largest factory piano (218 MB, about 9 s on a desktop)
/// shared by several instances, and below the time after which hosts report a plugin as hung.
/// Past it the program still arrives through `process()` (the async path) and `plugin.log`
/// says so.
pub(crate) const LOAD_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

impl NdMatrix1Plugin {
    /// Starts the library worker for the saved `.ns4b` (once per instance) and asks for the
    /// current `library_program` when it is not the one already asked for (a host
    /// re-initialises after a state load or a sample-rate change); later changes are sent from
    /// `process()`. Returns whether a request went out.
    pub fn start_library(&mut self, path: Option<std::path::PathBuf>) -> bool {
        if self.library.is_none() {
            self.library = auto_library::LibraryLink::start_with(
                path,
                self.load_tx.clone(),
                Some(self.params.library_state.clone()),
            );
        }
        self.request_library_program()
    }

    /// Puts the sound a restored project saved into the engine (TD-21): the program and presets
    /// from the project itself, then their sample banks from the library, if there is one. A
    /// saved program replaces the `library_program` slot, which is then not loaded over it.
    /// Runs on the host's main or control thread.
    pub(crate) fn restore_saved_sound(&mut self, library: Option<PathBuf>, sound: &SavedSound) {
        // Loads queued before the restore belong to the previous state.
        self.drain_loads();
        let (hold, overrides) = self.params.library_state.pending_rearm();
        let has_program = sound.program.as_ref().and_then(|p| p.decode()).is_some();
        if has_program {
            self.last_library_program = self.params.library_program.value();
            self.start_library(library);
        } else if self.start_library(library) {
            // Presets or sound picks alone: the `library_program` slot is the base.
            self.wait_for_library_program();
        }
        let mut presets = sound.presets.iter().filter(|p| p.decode().is_some());
        let mut scene = None;
        for job in sound.jobs() {
            if matches!(job, LoadJob::Preset { .. }) {
                // In the Layer Scene it was loaded in; the program's scene comes back after.
                scene.get_or_insert(self.engine.scene.scene_2_active);
                if let Some(p) = presets.next() {
                    self.engine.scene.scene_2_active = p.scene_2;
                }
            }
            self.loaded
                .apply(job, &mut self.engine, &self.params, &self.bin);
        }
        if let Some(scene) = scene {
            self.engine.scene.scene_2_active = scene;
        }
        // A preset load holds its groups again: the project's edits still win.
        self.params.program_hold.arm(hold);
        self.params.program_overrides.arm(overrides);
        if has_program {
            // Spent here, so a later program load does not arm them again.
            self.params.library_state.take_rearm();
        }
        // The base slot above went through the recording queue, which replaced the saved sound
        // with its own load: the project keeps what it restored. Before the worker reads it.
        let restored = sound.clone();
        self.params.library_state.record(|s| *s = restored);
        let Some(link) = &self.library else {
            return;
        };
        if link.request(auto_library::RESTORE_BANKS) {
            link.wait_handled(auto_library::RESTORE_BANKS, LOAD_WAIT);
        }
        self.drain_loads();
    }

    /// The library file this instance opens (D264): `NS4_LIBRARY`, else the path saved with the
    /// project, else the user's library. A project path that is gone is kept (the worker tries
    /// again and the editor says `library not found`); the file a project used is recorded in
    /// its state so the next save carries it. A path that changed since the last call asks the
    /// worker for the program again.
    pub fn resolve_library(&mut self) -> Option<PathBuf> {
        let state = Arc::clone(&self.params.library_state);
        let (path, status) = match &self.library_source {
            auto_library::LibrarySource::None => return None,
            auto_library::LibrarySource::Path(p) => (Some(p.clone()), LibraryStatus::Ready),
            #[cfg(test)]
            auto_library::LibrarySource::Project { user } => {
                let saved = state.path();
                let project = saved.as_deref().map(|p| (p, state.saved_identity()));
                library_state::resolve(None, project, user.as_deref())
            }
            auto_library::LibrarySource::Saved => {
                let env = std::env::var(nord_core::library_setting::LIBRARY_ENV).ok();
                let env = env.as_deref().map(str::trim).filter(|v| !v.is_empty());
                let forced = env.map(|v| {
                    (!v.eq_ignore_ascii_case(nord_core::library_setting::NO_LIBRARY))
                        .then(|| PathBuf::from(v))
                });
                let saved = state.path();
                let project = saved.as_deref().map(|p| (p, state.saved_identity()));
                let user = auto_library::saved_library();
                library_state::resolve(forced, project, user.as_deref())
            }
        };
        if let Some(p) = &path {
            state.remember(p);
        }
        // Compare with the file the worker was last pointed at, not with the state: a host that
        // restores the state after the first `initialize` has already replaced the state's path
        // by now (nih-plug re-runs `initialize` after `state.load`).
        if path != self.library_served {
            self.last_library_program = -1;
            self.library_served = path.clone();
        }
        if let Some(msg) = status.message() {
            auto_library::report(&msg);
        }
        state.set_status(status);
        path
    }

    /// Sends `library_program` to the worker when it differs from the last value sent. No
    /// allocation, no lock. `true` when a request went out; a refused one (queue full, no
    /// worker) is not remembered, so the next block sends it again.
    pub(crate) fn request_library_program(&mut self) -> bool {
        let want = self.params.library_program.value();
        if want == self.last_library_program {
            return false;
        }
        let sent = self.library.as_ref().is_some_and(|link| link.request(want));
        if sent {
            self.last_library_program = want;
        }
        sent
    }

    /// Waits for the worker to finish the program asked for in [`Self::start_library`] and
    /// applies what it queued, so the engine holds the program before the host's first block
    /// (a bounce renders right after `initialize`; SoundCraft builds its render instances
    /// without flagging them offline). Runs on the host's main or control thread, never the
    /// audio thread. Returns whether the worker finished in time.
    pub fn wait_for_library_program(&mut self) -> bool {
        let Some(link) = &self.library else {
            return true;
        };
        let started = std::time::Instant::now();
        let handled = link.wait_handled(self.last_library_program, LOAD_WAIT);
        self.drain_loads();
        auto_library::report(&format!(
            "program {}: {} after {} ms (applied: program={}, pianos={:?}, samples={:?})",
            library_select::label(self.last_library_program),
            if handled { "ready" } else { "still loading" },
            started.elapsed().as_millis(),
            self.loaded.program.is_some(),
            self.loaded
                .pianos
                .iter()
                .map(Option::is_some)
                .collect::<Vec<_>>(),
            self.loaded
                .samples
                .iter()
                .map(Option::is_some)
                .collect::<Vec<_>>()
        ));
        handled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_worker_nothing_is_requested_and_the_wait_is_over_at_once() {
        let mut plugin = NdMatrix1Plugin::default();
        // No library: no worker, so the default A:11 cannot be sent.
        assert!(!plugin.start_library(None));
        assert!(plugin.library.is_none());
        assert!(plugin.wait_for_library_program());
        assert!(LOAD_WAIT.as_secs() == 15);
    }
}
