//! What a host project remembers about the sound library (D264): the `.ns4b` path with a cheap
//! identity check, and which parameter groups the user had edited on top of the loaded program.
//!
//! Before D264 the project saved only the `library_program` parameter. The library path lived in
//! the per-user `config.json` (`ns4 library set`), so a project opened on a machine without that
//! setting, or after the library moved, started in the built-in fallback, and the restored edits
//! were overwritten by the program the library worker loaded (`ProgramHold::hold` takes the
//! restored host values as the new baseline). No library bytes are stored: only a path, a size
//! and a short hash (D20, D128).
//!
//! Since TD-21 the project also carries the loaded sound itself (`saved_sound.rs`: the program
//! and preset blocks of the user's own patch, never samples) and the names of the edited
//! parameters, so a reopened project plays the same without the library index.
//!
//! Threads: the host's main thread serializes and restores ([`PersistentField`]), the editor and
//! the library worker read and write the path and status under a mutex, and the audio thread only
//! swaps the two re-arm masks (relaxed atomics, no lock).

use crate::program_hold::MasterRef;
use crate::program_hold::MovedHandle;
use crate::saved_sound::SavedSound;
use nih_plug::params::persist::PersistentField;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

/// Bytes hashed from the start of the file for [`Identity::head_hash`]. ASSUMED: the first
/// 64 KiB of a `.ns4b` (the first stored entry) differ between libraries and cost no more than
/// a page read on an external volume; a file edited elsewhere keeps the head but changes size.
/// What would confirm it: two different factory restores (v1.66 vs another) differing in size or
/// head; a same-size edit that keeps the head would go unnoticed (the file stamp in the worker
/// still re-indexes it).
const HEAD_BYTES: usize = 64 * 1024;

/// Size and header hash of the library file at save time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub size: u64,
    /// FNV-1a 64 of the first [`HEAD_BYTES`] bytes.
    pub head_hash: u64,
}

impl Identity {
    /// Identity of the file at `path`; `None` when it cannot be read.
    pub fn of(path: &Path) -> Option<Self> {
        let mut file = std::fs::File::open(path).ok()?;
        let size = file.metadata().ok()?.len();
        let mut head = Vec::with_capacity(HEAD_BYTES);
        file.by_ref()
            .take(HEAD_BYTES as u64)
            .read_to_end(&mut head)
            .ok()?;
        let head_hash = nord_core::firmware_setting::fnv1a64(&head);
        Some(Self { size, head_hash })
    }
}

/// Version written to `LibraryRef::version`. A blob with a higher one (a newer build) keeps its
/// path but its masks are dropped: the `Group` bit positions may mean something else there.
pub const VERSION: u32 = 1;

/// The serialized form (the `library-state` persist key). `hold_armed` bits are
/// `program_hold::Group` positions, an append-only persisted format (pinned by a test there). Every field is optional so an older
/// blob, or one from a newer build, still loads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryRef {
    #[serde(default)]
    pub version: u32,
    /// Library path as the user's machine had it.
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub identity: Option<Identity>,
    /// Groups of `ProgramHold` the host had moved after the program load (the edits).
    #[serde(default)]
    pub hold_armed: u32,
    /// Touch / Mod 2 flags of `ProgramOverrides` armed at save time.
    #[serde(default)]
    pub overrides_armed: u32,
    /// Ids of the edited parameters. `None` (projects saved before): the whole armed groups.
    #[serde(default)]
    pub moved: Option<Vec<String>>,
    /// Master level (`f32` bits) at the load that wrote each layer's level: a moved master level
    /// scales that layer from it.
    #[serde(default)]
    pub master_ref: Option<MasterRef>,
    /// The program, presets and sound choices loaded in this instance.
    #[serde(default)]
    pub sound: Option<SavedSound>,
}

/// Where the library stands, for the editor and `plugin.log`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LibraryStatus {
    /// Nothing set: the built-in sounds play.
    #[default]
    NoLibrary,
    /// The file was found and matches what the project saved (or nothing was saved to compare).
    Ready,
    /// Found, but its size or header differ from what the project was saved with.
    Changed,
    /// The saved path was gone; the same file was found at the user's saved library path.
    Relocated(String),
    /// Not found. The worker tries again every few seconds and on a re-selected path.
    Missing(String),
}

impl LibraryStatus {
    /// The line the editor shows; `None` when nothing needs saying.
    pub fn message(&self) -> Option<String> {
        match self {
            Self::NoLibrary | Self::Ready => None,
            Self::Changed => Some("sound library changed since the project was saved".into()),
            Self::Relocated(from) => Some(format!("sound library found elsewhere (was {from})")),
            Self::Missing(p) => Some(format!(
                "library not found: {p} (the project keeps its settings; mount the volume or open the .ns4b again)"
            )),
        }
    }
}

/// The persisted field of `Stage4Params`.
pub struct LibraryPersist {
    data: Mutex<LibraryRef>,
    status: Mutex<LibraryStatus>,
    /// Live masks of the hold table and the overrides, read when the host saves.
    hold_armed: Arc<AtomicU32>,
    overrides_armed: Arc<AtomicU32>,
    /// Masks restored from the project, applied once after the first program load.
    pending_hold: AtomicU32,
    pending_overrides: AtomicU32,
    /// The hold table's moved flags.
    moved: MovedHandle,
    /// A restored sound `initialize` has not applied yet.
    pending_sound: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl LibraryPersist {
    pub fn new(
        hold_armed: Arc<AtomicU32>,
        overrides_armed: Arc<AtomicU32>,
        moved: MovedHandle,
    ) -> Self {
        Self {
            data: Mutex::default(),
            status: Mutex::default(),
            hold_armed,
            overrides_armed,
            pending_hold: AtomicU32::new(0),
            pending_overrides: AtomicU32::new(0),
            moved,
            pending_sound: AtomicBool::new(false),
        }
    }

    /// The path saved with (or chosen for) this instance.
    pub fn path(&self) -> Option<PathBuf> {
        lock(&self.data).path.as_ref().map(PathBuf::from)
    }

    /// Records `path` (and its identity, when readable) as this instance's library.
    pub fn remember(&self, path: &Path) {
        // The read may touch a slow or hung volume: never under the lock the host's save and the
        // editor's per-frame `path()` take.
        let identity = Identity::of(path);
        let mut d = lock(&self.data);
        d.version = VERSION;
        d.path = Some(path.display().to_string());
        d.identity = identity.or(d.identity);
    }

    /// The sound of this instance, as the project saves it.
    pub fn sound(&self) -> Option<SavedSound> {
        lock(&self.data).sound.clone()
    }

    /// Records a load or a sound choice. Never call it from the audio thread.
    pub fn record(&self, change: impl FnOnce(&mut SavedSound)) {
        let mut d = lock(&self.data);
        d.version = VERSION;
        change(d.sound.get_or_insert_default());
    }

    /// The engine's Layer Scene, for a load being recorded.
    pub fn scene_2(&self) -> bool {
        self.moved.scene_2()
    }

    /// The restored sound, once: the caller applies it to the engine.
    pub fn take_restored_sound(&self) -> Option<SavedSound> {
        if !self.pending_sound.swap(false, Relaxed) {
            return None;
        }
        self.sound().filter(|s| !s.is_empty())
    }

    /// The masks waiting for the first program load, `(hold, overrides)`, left in place.
    pub fn pending_rearm(&self) -> (u32, u32) {
        (
            self.pending_hold.load(Relaxed),
            self.pending_overrides.load(Relaxed),
        )
    }

    /// The identity saved with the project.
    pub fn saved_identity(&self) -> Option<Identity> {
        lock(&self.data).identity
    }

    pub fn set_status(&self, s: LibraryStatus) {
        *lock(&self.status) = s;
    }

    pub fn status(&self) -> LibraryStatus {
        lock(&self.status).clone()
    }

    /// Takes the masks restored from the project: `(hold, overrides)`, once. Lock-free.
    pub fn take_rearm(&self) -> (u32, u32) {
        (
            self.pending_hold.swap(0, Relaxed),
            self.pending_overrides.swap(0, Relaxed),
        )
    }
}

impl<'a> PersistentField<'a, LibraryRef> for LibraryPersist {
    fn set(&self, mut new_value: LibraryRef) {
        if new_value.version > VERSION {
            new_value.hold_armed = 0;
            new_value.overrides_armed = 0;
            new_value.moved = None;
            new_value.sound = None;
            new_value.master_ref = None;
        }
        self.moved.restore(new_value.moved.as_deref());
        self.moved.restore_master(new_value.master_ref);
        self.pending_sound.store(new_value.sound.is_some(), Relaxed);
        self.pending_hold.store(new_value.hold_armed, Relaxed);
        self.pending_overrides
            .store(new_value.overrides_armed, Relaxed);
        *lock(&self.data) = new_value;
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&LibraryRef) -> R,
    {
        let mut v = lock(&self.data).clone();
        // Restored masks wait in `pending_*` until the first program applies: a save before then
        // (volume not mounted, an autosave) must carry them, or the edits are lost for good.
        v.hold_armed = self.hold_armed.load(Relaxed) | self.pending_hold.load(Relaxed);
        v.overrides_armed =
            self.overrides_armed.load(Relaxed) | self.pending_overrides.load(Relaxed);
        v.moved = self.moved.moved(self.pending_hold.load(Relaxed) != 0);
        v.master_ref = self
            .moved
            .saved_master(self.pending_hold.load(Relaxed) != 0);
        f(&v)
    }
}

impl<'a> PersistentField<'a, LibraryRef> for Arc<LibraryPersist> {
    fn set(&self, new_value: LibraryRef) {
        self.as_ref().set(new_value);
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&LibraryRef) -> R,
    {
        self.as_ref().map(f)
    }
}

mod resolve;
pub use resolve::resolve;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto_library::support::two_program_backup;

    fn persist() -> LibraryPersist {
        LibraryPersist::new(Arc::default(), Arc::default(), Default::default())
    }

    fn json(p: &LibraryPersist) -> String {
        p.map(|v| serde_json::to_string(v).unwrap())
    }

    #[test]
    fn the_blob_round_trips_path_identity_and_the_armed_masks() {
        let file = two_program_backup("state-rt");
        let a = persist();
        a.remember(&file);
        a.hold_armed.store(0b101, Relaxed);
        a.overrides_armed.store(0b11, Relaxed);
        let text = json(&a);
        let b = persist();
        b.set(serde_json::from_str(&text).unwrap());
        let _ = std::fs::remove_file(&file);
        assert_eq!(b.path(), Some(file));
        assert_eq!(b.saved_identity(), a.saved_identity());
        assert!(b.saved_identity().is_some());
        assert_eq!(b.take_rearm(), (0b101, 0b11));
        assert_eq!(b.take_rearm(), (0, 0), "applied once");
    }

    #[test]
    fn a_blob_without_the_new_fields_still_loads() {
        let p = persist();
        p.set(serde_json::from_str("{}").unwrap());
        assert_eq!(p.path(), None);
        p.set(serde_json::from_str(r#"{"path":"/a.ns4b","future":1}"#).unwrap());
        assert_eq!(p.path(), Some(PathBuf::from("/a.ns4b")));
        assert_eq!(p.take_rearm(), (0, 0));
    }

    #[test]
    fn identity_tracks_size_and_header_not_the_name() {
        let a = two_program_backup("id-a");
        let b = two_program_backup("id-b");
        let (ia, ib) = (Identity::of(&a), Identity::of(&b));
        std::fs::write(&b, b"x").unwrap();
        let ic = Identity::of(&b);
        let _ = (std::fs::remove_file(&a), std::fs::remove_file(&b));
        assert_eq!(ia, ib, "same bytes, other name");
        assert_ne!(ia, ic);
        assert_eq!(Identity::of(Path::new("/no/such/file")), None);
    }

    #[test]
    fn masks_restored_but_not_yet_applied_are_saved_again() {
        let a = persist();
        a.set(LibraryRef {
            version: VERSION,
            path: Some("/Volumes/X/f.ns4b".into()),
            hold_armed: 0b110,
            overrides_armed: 0b1,
            ..Default::default()
        });
        let saved: LibraryRef = serde_json::from_str(&json(&a)).unwrap();
        assert_eq!((saved.hold_armed, saved.overrides_armed), (0b110, 0b1));
        a.hold_armed.store(0b1000, Relaxed);
        let saved: LibraryRef = serde_json::from_str(&json(&a)).unwrap();
        assert_eq!(saved.hold_armed, 0b1110, "live and pending");
        assert_eq!(a.take_rearm(), (0b110, 0b1));
    }

    #[test]
    fn a_blob_from_a_newer_build_keeps_the_path_and_drops_the_masks() {
        let a = persist();
        a.set(LibraryRef {
            version: VERSION + 1,
            path: Some("/a.ns4b".into()),
            hold_armed: 0b11,
            ..Default::default()
        });
        assert_eq!(a.path(), Some(PathBuf::from("/a.ns4b")));
        assert_eq!(a.take_rearm(), (0, 0));
        assert_eq!(a.map(|v| v.hold_armed), 0);
    }
}
