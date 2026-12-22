//! The `ns4-library` thread: decodes the requested program and its banks and queues them for
//! `process()`. It stops as soon as the plugin instance closes its [`super::LibraryLink`]
//! (between decodes and inside every wait), so a host that unloads the plugin module never
//! leaves this code running.

use super::archive::{
    bank_key, current_stamp, decode_program, index, read_entry, short_name, wanted_sounds, Indexed,
    Wanted,
};
use super::handled::Handled;
use super::{report, QUEUE_WAIT, RESTORE_BANKS, WAVE_TABLES_WAIT};
use crate::library_select::{label, location};
use crate::library_state::LibraryPersist;
use crate::loader::{LoadJob, LoadSender, Refused};
use crate::shared_sounds::Shared;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use nord_core::piano::NpnoSound;
use nord_core::synth::SynthSampleSound;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Decoded banks shared by every instance of this process (`shared_sounds.rs`), by
/// [`bank_key`].
static PIANOS: Shared<NpnoSound> = Shared::new();
static SAMPLES: Shared<SynthSampleSound> = Shared::new();

/// How often a request for a library that is not there is tried again (an external volume
/// mounted after the host started). ASSUMED: a few seconds is quick enough for a user who just
/// mounted a disk and costs one `stat` per try. What would confirm it: a mount on a real macOS
/// external volume showing the program within a few seconds of the mount.
#[cfg(not(test))]
const RETRY_EVERY: Duration = Duration::from_secs(5);
#[cfg(test)]
const RETRY_EVERY: Duration = Duration::from_millis(100);

const CLOSING: &str = "the plugin instance is closing";

pub(super) struct Worker {
    pub(super) path: PathBuf,
    loads: LoadSender,
    /// Records the newest handled request (`LibraryLink::wait_handled`).
    done: Arc<Handled>,
    /// Set by the link's `Drop`: finish at once.
    closed: Arc<AtomicBool>,
    /// The library, indexed on the first request.
    pub(super) archive: Option<Arc<Indexed>>,
    /// Banks of the current program, kept alive here (the process-wide `PIANOS` / `SAMPLES`
    /// hold only weak references; a factory piano is hundreds of megabytes).
    pub(super) pianos: HashMap<String, Arc<NpnoSound>>,
    pub(super) samples: HashMap<String, Arc<SynthSampleSound>>,
    wave_bank_sent: bool,
    /// The OS update tables were waited for once and did not come: do not wait again.
    wave_wait_failed: bool,
    /// The project's library reference: the path to follow (restored late, or chosen in the
    /// editor) and where the status is reported (D264).
    pub(super) state: Option<Arc<LibraryPersist>>,
    /// The request to try again because the library file was not there, with its generation.
    pub(super) retry: Option<(u64, i32)>,
    /// The last `not loaded` line reported, so a retry that fails the same way is not logged again.
    last_failure: Option<String>,
    /// Tests: `load` panics for this location (a decoder bug the guard in `handle` must survive).
    #[cfg(test)]
    panic_on_load: Option<u16>,
}

impl Worker {
    pub(super) fn new(
        path: PathBuf,
        loads: LoadSender,
        done: Arc<Handled>,
        closed: Arc<AtomicBool>,
        state: Option<Arc<LibraryPersist>>,
    ) -> Self {
        Self {
            state,
            retry: None,
            last_failure: None,
            path,
            loads,
            done,
            closed,
            archive: None,
            pianos: HashMap::new(),
            samples: HashMap::new(),
            wave_bank_sent: false,
            wave_wait_failed: false,
            #[cfg(test)]
            panic_on_load: None,
        }
    }

    pub(super) fn run(mut self, rx: Receiver<(u64, i32)>) {
        loop {
            let next = match self.retry {
                Some(again) => match rx.recv_timeout(RETRY_EVERY) {
                    Ok(request) => request,
                    Err(RecvTimeoutError::Timeout) => again,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match rx.recv() {
                    Ok(request) => request,
                    Err(_) => return,
                },
            };
            let (mut generation, mut want) = next;
            // Only the newest request matters when the host scrubbed through several.
            while let Ok((later_generation, later)) = rx.try_recv() {
                generation = later_generation;
                want = later;
            }
            if self.closing() {
                return;
            }
            self.retry = None;
            self.handle(want);
            if self.retry.is_some() {
                self.retry = Some((generation, want));
            }
            self.done.record(generation, want);
        }
    }

    /// Handles one request. A panic in a decoder (a hostile or corrupt library) is caught and
    /// reported like any failed load, so the caller still records the generation: without that
    /// the thread would die, later requests would go unanswered and every `initialize` would
    /// wait out its whole timeout.
    fn handle(&mut self, want: i32) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.follow_state();
            if let Some(flat) = location(want) {
                match self.load(flat) {
                    Ok(name) => {
                        self.note_found();
                        self.last_failure = None;
                        report(&format!("program {} loaded: {name}", label(want)));
                    }
                    Err(e) => {
                        // A retry of the same failure stays quiet: one line per change, not one
                        // per 5 s per instance in `plugin.log`.
                        let msg = format!("program {} not loaded ({e})", label(want));
                        if self.last_failure.as_deref() != Some(msg.as_str()) {
                            report(&msg);
                            self.last_failure = Some(msg);
                        }
                        self.note_missing();
                    }
                }
            } else if want == 0 {
                self.unload();
            } else if want == RESTORE_BANKS {
                match self.restore_banks() {
                    Ok(()) => self.note_found(),
                    Err(e) => {
                        report(&format!("sounds of the saved project not loaded ({e})"));
                        self.note_missing();
                    }
                }
            }
        }));
        if let Err(payload) = result {
            let what = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            report(&format!(
                "program {} not loaded (the decoder panicked: {what})",
                label(want)
            ));
        }
    }

    /// Off: the engine goes back to the host parameters (`LoadJob::Unload`); the banks kept here
    /// are released too.
    fn unload(&mut self) {
        self.pianos.clear();
        self.samples.clear();
        match self.push(LoadJob::Unload) {
            Ok(()) => report("program Off: library program released"),
            Err(e) => report(&format!("program Off not applied ({e})")),
        }
    }

    fn closing(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// `Err` once the link is dropped, so a load stops between its stages.
    fn check_open(&self) -> Result<(), String> {
        if self.closing() {
            Err(CLOSING.to_string())
        } else {
            Ok(())
        }
    }

    /// The indexed library. A file replaced on disk since it was indexed (another stamp) is
    /// indexed again, and the banks decoded from the old file are let go: the next request after
    /// `ns4 library set` or a re-export plays the new file without a restart.
    fn open(&mut self) -> Result<Arc<Indexed>, String> {
        if self
            .archive
            .as_ref()
            .is_some_and(|a| a.stamp != current_stamp(&self.path))
        {
            report("the sound library changed on disk: reading it again");
            self.archive = None;
            self.pianos.clear();
            self.samples.clear();
        }
        if self.archive.is_none() {
            self.archive = Some(Arc::new(index(&self.path)?));
        }
        self.archive
            .clone()
            .ok_or_else(|| "library not open".to_string())
    }

    /// Decodes the program at `flat` and its sounds, then queues them. Returns the program name.
    fn load(&mut self, flat: u16) -> Result<String, String> {
        #[cfg(test)]
        if self.panic_on_load == Some(flat) {
            panic!("injected decoder panic at {flat}");
        }
        let lib = self.open()?;
        let entry = lib
            .slots
            .iter()
            .find(|(l, _)| *l == flat)
            .map(|(_, n)| n.clone())
            .ok_or_else(|| "no program at that location in the library".to_string())?;
        let prog = decode_program(&self.path, &lib.archive, &entry)?;
        let name = prog.name.clone();
        let (pianos, samples) = wanted_sounds(&lib.archive, &prog);
        let program = LoadJob::Program(Box::new(prog));
        self.queue_sounds(&lib, Some(program), pianos, samples, true)?;
        Ok(name)
    }

    /// The banks of the sound the project saved: the hand-picked entries, else what its program
    /// and presets name. The program itself is already in (TD-21).
    fn restore_banks(&mut self) -> Result<(), String> {
        let Some(sound) = self.state.as_ref().and_then(|s| s.sound()) else {
            return Ok(());
        };
        let lib = self.open()?;
        let mut pianos: [Wanted; 2] = Default::default();
        let mut samples: [Wanted; 3] = Default::default();
        let program = sound.program.as_ref().and_then(|p| p.decode());
        if let Some(prog) = &program {
            (pianos, samples) = wanted_sounds(&lib.archive, prog);
        }
        for (preset, _) in sound.presets.iter().filter_map(|p| p.decode()) {
            let refs = preset.resolve_sounds(&lib.archive);
            for (slot, named) in pianos.iter_mut().zip([refs.piano_a, refs.piano_b]) {
                *slot = named.or(slot.take());
            }
            for (slot, named) in samples
                .iter_mut()
                .zip([refs.synth_a, refs.synth_b, refs.synth_c])
            {
                *slot = named.or(slot.take());
            }
        }
        for (slot, picked) in pianos.iter_mut().chain(&mut samples).zip(&sound.banks) {
            *slot = picked.clone().or(slot.take());
        }
        // Without a saved program the slot program's banks stay where nothing else names one.
        self.queue_sounds(&lib, None, pianos, samples, program.is_some())
    }

    /// Decodes the banks and queues `first`, then them, then the WAVE stage.
    fn queue_sounds(
        &mut self,
        lib: &Indexed,
        first: Option<LoadJob>,
        pianos: [Wanted; 2],
        samples: [Wanted; 3],
        clear_unnamed: bool,
    ) -> Result<(), String> {
        let mut jobs: Vec<LoadJob> = Vec::with_capacity(7);
        jobs.extend(first);
        for (slot_b, want) in [(false, &pianos[0]), (true, &pianos[1])] {
            self.check_open()?;
            let sound = match want {
                Some(e) => self.piano(lib, e),
                None => None,
            };
            if clear_unnamed || want.is_some() {
                jobs.push(LoadJob::Piano { slot_b, sound });
            }
        }
        for (layer, want) in samples.iter().enumerate() {
            self.check_open()?;
            let sound = match want {
                Some(e) => self.sample(lib, e),
                None => None,
            };
            if clear_unnamed || want.is_some() {
                jobs.push(LoadJob::Sample { layer, sound });
            }
        }
        // Keep only what this program uses (the engine holds its own `Arc`s).
        self.pianos
            .retain(|k, _| pianos.iter().flatten().any(|w| w == k));
        self.samples
            .retain(|k, _| samples.iter().flatten().any(|w| w == k));

        if !self.wave_bank_sent && self.wave_tables_ready() {
            nord_core::synth::prepare_wave_bank();
            jobs.push(LoadJob::WaveBank(true));
            self.wave_bank_sent = true;
        }
        for job in jobs {
            self.push(job)?;
        }
        Ok(())
    }

    fn piano(&mut self, lib: &Indexed, entry: &str) -> Option<Arc<NpnoSound>> {
        if let Some(s) = self.pianos.get(entry) {
            return Some(Arc::clone(s));
        }
        let key = bank_key(&self.path, &lib.stamp, entry);
        let decoded = PIANOS.get_or_decode(&key, || {
            let mut sound = read_entry(&self.path, &lib.archive, entry)
                .and_then(|b| NpnoSound::from_npno_bytes(&b))?;
            if sound.name.is_empty() {
                sound.name = short_name(entry).to_string();
            }
            Ok(sound)
        });
        match decoded {
            Ok(sound) => {
                self.pianos.insert(entry.to_string(), Arc::clone(&sound));
                Some(sound)
            }
            Err(e) => {
                report(&format!("piano '{entry}' not loaded ({e})"));
                None
            }
        }
    }

    fn sample(&mut self, lib: &Indexed, entry: &str) -> Option<Arc<SynthSampleSound>> {
        if let Some(s) = self.samples.get(entry) {
            return Some(Arc::clone(s));
        }
        let key = bank_key(&self.path, &lib.stamp, entry);
        let decoded = SAMPLES.get_or_decode(&key, || {
            let mut sound = read_entry(&self.path, &lib.archive, entry)
                .and_then(|b| SynthSampleSound::from_nsmp4_bytes(&b).map_err(|e| e.to_string()))?;
            if sound.name.is_empty() {
                sound.name = short_name(entry).to_string();
            }
            Ok(sound)
        });
        match decoded {
            Ok(sound) => {
                self.samples.insert(entry.to_string(), Arc::clone(&sound));
                Some(sound)
            }
            Err(e) => {
                report(&format!("sample bank '{entry}' not loaded ({e})"));
                None
            }
        }
    }

    /// Queues one job, waiting for `process()` to make room (the queue is drained only while
    /// the host runs the plugin). Returns at once when the link is dropped or the queue has no
    /// receiver any more.
    pub(super) fn push(&self, mut job: LoadJob) -> Result<(), String> {
        let deadline = Instant::now() + QUEUE_WAIT;
        loop {
            self.check_open()?;
            match self.loads.push(job) {
                Ok(()) => return Ok(()),
                Err(Refused::Closed) => return Err(CLOSING.to_string()),
                Err(Refused::Full(back)) => {
                    if Instant::now() > deadline {
                        return Err("the plugin is not processing audio".to_string());
                    }
                    job = back;
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }

    /// Whether the OS update tables are in: waits a little for the install thread
    /// (`wave_tables::install_saved_in_background`) when a file is configured, so the first
    /// program already plays its WAVE sounds from the real tables. Waits only once: a file that
    /// never installs (moved, broken) does not cost every later program change the wait.
    fn wave_tables_ready(&mut self) -> bool {
        if nord_core::synth::wave_tables_installed() {
            return true;
        }
        if self.wave_wait_failed {
            return false;
        }
        let env = std::env::var(crate::wave_tables::WAVE_TABLES_ENV).ok();
        let config = nord_core::user_config::default_config_path();
        if crate::wave_tables::saved_path(env.as_deref(), config.as_deref()).is_none() {
            return false;
        }
        let deadline = Instant::now() + WAVE_TABLES_WAIT;
        while Instant::now() < deadline && !self.closing() {
            if nord_core::synth::wave_tables_installed() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.wave_wait_failed = true;
        report(&format!(
            "OS update tables not installed after {} s: WAVE sounds play from the placeholder \
             tables until a later program load finds them",
            WAVE_TABLES_WAIT.as_secs()
        ));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto_library::support::two_program_backup;
    use crate::loader::load_queue;

    fn worker(loads: LoadSender, closed: Arc<AtomicBool>) -> Worker {
        let done = Arc::new(Handled::default());
        Worker::new(PathBuf::from("unused.ns4b"), loads, done, closed, None)
    }

    #[test]
    fn a_push_returns_at_once_when_the_queue_has_no_receiver_or_the_link_is_closed() {
        let (tx, rx) = load_queue(1);
        let w = worker(tx, Arc::new(AtomicBool::new(false)));
        drop(rx);
        let t = Instant::now();
        assert!(w.push(LoadJob::WaveBank(true)).is_err());
        assert!(t.elapsed() < Duration::from_secs(1), "no 30 s retry loop");

        let (tx, rx) = load_queue(1);
        tx.push(LoadJob::WaveBank(false)).unwrap();
        let closed = Arc::new(AtomicBool::new(true));
        let w = worker(tx, closed);
        let t = Instant::now();
        assert_eq!(w.push(LoadJob::WaveBank(true)), Err(CLOSING.to_string()));
        assert!(t.elapsed() < Duration::from_secs(1));
        assert!(matches!(rx.pop(), Some(LoadJob::WaveBank(false))));
    }

    #[test]
    fn a_failed_wave_table_wait_is_remembered_and_a_closed_worker_loads_nothing() {
        let (tx, _rx) = load_queue(1);
        let mut w = worker(tx, Arc::new(AtomicBool::new(false)));
        w.wave_wait_failed = true;
        let t = Instant::now();
        let ready = w.wave_tables_ready();
        assert!(t.elapsed() < Duration::from_secs(1));
        assert_eq!(ready, nord_core::synth::wave_tables_installed());
        w.closed.store(true, Ordering::SeqCst);
        assert_eq!(w.check_open(), Err(CLOSING.to_string()));
        assert!(w.load(0).is_err());
    }

    #[test]
    fn a_decoder_panic_is_reported_and_the_next_request_is_still_handled() {
        let path = two_program_backup("panic");
        let (tx, rx) = load_queue(16);
        let done = Arc::new(Handled::default());
        let mut w = Worker::new(
            path.clone(),
            tx,
            Arc::clone(&done),
            Arc::new(AtomicBool::new(false)),
            None,
        );
        // Program 1 is location 0 (A:11); the panic hits it, program 2 (A:12) loads normally.
        w.panic_on_load = location(1);
        let (req_tx, req_rx) = crossbeam_channel::bounded(8);
        let thread = std::thread::spawn(move || w.run(req_rx));

        req_tx.send((1, 1)).unwrap();
        let t = Instant::now();
        assert!(
            done.wait(1, 1, Duration::from_secs(10)),
            "recorded as handled"
        );
        assert!(t.elapsed() < Duration::from_secs(5), "not the 15 s timeout");
        assert!(rx.is_empty(), "the panicking load queued nothing");

        req_tx.send((2, 2)).unwrap();
        assert!(
            done.wait(2, 2, Duration::from_secs(10)),
            "the worker survived and handled the next request"
        );
        assert!(matches!(rx.pop(), Some(LoadJob::Program(p)) if p.name == "Second"));

        req_tx.send((3, 0)).unwrap(); // Off works after a panic too: the thread is alive
        assert!(done.wait(3, 0, Duration::from_secs(10)));
        drop(req_tx);
        thread.join().expect("the worker thread did not die");
        let _ = std::fs::remove_file(&path);
    }
}
