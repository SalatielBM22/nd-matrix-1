//! Asynchronous `.npno` / `.nsmp4` / dropped-file loading for the library drawer.

use super::{short_name, BackupLibraryState, LibraryLoadOutcome};
use crate::panel::FwMessage;
use nord_core::cbin::CbinFile;
use nord_core::piano::NpnoSound;
use nord_core::synth::SynthSampleSound;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;

/// Decodes a piano file by extension: `.sfz` through `NpnoSound::from_sfz_path` (the WAV or
/// FLAC samples it names are read from beside it), anything else as a `.npno`.
fn decode_piano_file(path: &std::path::Path) -> Result<NpnoSound, String> {
    let is_sfz = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("sfz"));
    if is_sfz {
        return NpnoSound::from_sfz_path(path).map_err(|e| format!("SFZ load error: {e}"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read .npno: {e}"))?;
    NpnoSound::from_npno_bytes(&bytes).map_err(|e| format!("NPNO decode error: {e}"))
}

impl BackupLibraryState {
    /// Schedules decoding of a `.npno` entry from the opened `.ns4b` archive (or serves from cache).
    pub fn request_piano_entry(&mut self, entry_name: &str) {
        self.schedule_piano_entry(entry_name, self.piano_slot_b, false);
        if self.auto_close_on_load {
            self.drawer_open = false;
        }
    }

    pub(super) fn schedule_piano_entry(
        &mut self,
        entry_name: &str,
        slot_b: bool,
        from_program: bool,
    ) {
        self.schedule_piano(entry_name, slot_b, from_program, false);
    }

    /// The sound a Preset Library load names.
    pub(super) fn schedule_preset_piano(&mut self, entry_name: &str, slot_b: bool) {
        self.schedule_piano(entry_name, slot_b, false, true);
    }

    pub(super) fn next_piano_ticket(&mut self, slot_b: bool) -> u64 {
        let t = crate::panel::ui_state::next_order();
        self.piano_ticket[usize::from(slot_b)] = t;
        t
    }

    fn schedule_piano(
        &mut self,
        entry_name: &str,
        slot_b: bool,
        from_program: bool,
        from_preset: bool,
    ) {
        let ticket = self.next_piano_ticket(slot_b);
        if let Some(cached) = self.piano_cache.get(entry_name) {
            let _ = self.result_tx.send(LibraryLoadOutcome::Piano {
                key: entry_name.to_string(),
                slot_b,
                sound: Arc::clone(cached),
                from_program,
                ticket,
                from_preset,
            });
            return;
        }
        let Some((path, archive, real)) = self.source_of(entry_name) else {
            self.error_message = Some("Open an .ns4b archive first".to_string());
            self.notices.push(FwMessage::PianoNotFound);
            return;
        };
        let entry = entry_name.to_string();
        let tx = self.result_tx.clone();
        self.pending_jobs += 1;
        self.status_message = format!("Decoding .npno: {}...", short_name(&entry));
        self.error_message = None;

        std::thread::spawn(move || {
            let outcome = File::open(&path)
                .map_err(|e| format!("open backup failed: {e}"))
                .and_then(|f| {
                    let mut r = BufReader::new(f);
                    archive
                        .read_entry(&mut r, &real)
                        .map_err(|e| format!("read '{entry}' failed: {e}"))
                })
                .and_then(|bytes| NpnoSound::from_npno_bytes(&bytes));

            let msg = match outcome {
                Ok(mut sound) => {
                    if sound.name.is_empty() {
                        sound.name = short_name(&entry).to_string();
                    }
                    LibraryLoadOutcome::Piano {
                        key: entry,
                        slot_b,
                        sound: Arc::new(sound),
                        from_program,
                        ticket,
                        from_preset,
                    }
                }
                Err(e) => LibraryLoadOutcome::Error(format!("NPNO decode error: {e}")),
            };
            let _ = tx.send(msg);
        });
    }

    /// Schedules decoding of a `.nsmp4` entry from the opened `.ns4b` archive (or serves from cache).
    /// The next preset ticket of `layer`: older normal loads of it no longer apply their preset.
    pub(super) fn next_sample_ticket(&mut self, layer: usize) -> u64 {
        let t = crate::panel::ui_state::next_order();
        self.sample_ticket[layer.min(2)] = t;
        t
    }

    /// A program or Preset Library load sets every layer's values itself: a normal sample load
    /// still decoding must not overwrite them with its preset when it finishes.
    /// Supersedes only the sample load of one Synth layer (a single-layer Preset Library load).
    pub(super) fn invalidate_sample_layer(&mut self, layer: usize) {
        self.sample_ticket[layer.min(2)] = crate::panel::ui_state::next_order();
    }

    pub(super) fn invalidate_sample_presets(&mut self) {
        let stamp = crate::panel::ui_state::next_order();
        self.sample_ticket = [stamp; 3];
    }

    /// A normal load: the sample's preset is applied to the layer (manual p.29).
    pub fn request_sample_entry(&mut self, entry_name: &str) {
        self.schedule_sample_entry(entry_name, self.synth_layer_idx.min(2), false, true);
        if self.auto_close_on_load {
            self.drawer_open = false;
        }
    }

    /// KEEP EDITS load (Waveform held while turning CAT / SAMPLE): audio swap only.
    pub fn request_sample_entry_keep_edits(&mut self, entry_name: &str) {
        self.schedule_sample_entry(entry_name, self.synth_layer_idx.min(2), false, false);
        if self.auto_close_on_load {
            self.drawer_open = false;
        }
    }

    pub(super) fn schedule_sample_entry(
        &mut self,
        entry_name: &str,
        layer_idx: usize,
        from_program: bool,
        apply_preset: bool,
    ) {
        let layer_idx = layer_idx.min(2);
        // Every load of the layer takes a ticket, KEEP EDITS and program loads included, so an
        // older normal decode that finishes later no longer applies its preset over them.
        let ticket = self.next_sample_ticket(layer_idx);
        if let Some(cached) = self.sample_cache.get(entry_name) {
            let _ = self.result_tx.send(LibraryLoadOutcome::SynthSample {
                key: entry_name.to_string(),
                layer_idx,
                sound: Arc::clone(cached),
                from_program,
                ticket,
                apply_preset,
            });
            return;
        }
        let Some((path, archive, real)) = self.source_of(entry_name) else {
            self.error_message = Some("Open an .ns4b archive first".to_string());
            self.notices.push(FwMessage::SampleNotFound);
            return;
        };
        let entry = entry_name.to_string();
        let tx = self.result_tx.clone();
        self.pending_jobs += 1;
        self.status_message = format!("Decoding .nsmp4: {}...", short_name(&entry));
        self.error_message = None;

        std::thread::spawn(move || {
            let outcome = File::open(&path)
                .map_err(|e| format!("open backup failed: {e}"))
                .and_then(|f| {
                    let mut r = BufReader::new(f);
                    archive
                        .read_entry(&mut r, &real)
                        .map_err(|e| format!("read '{entry}' failed: {e}"))
                })
                .and_then(|bytes| {
                    SynthSampleSound::from_nsmp4_bytes(&bytes).map_err(|e| format!("{e}"))
                });

            let msg = match outcome {
                Ok(mut sound) => {
                    if sound.name.is_empty() {
                        sound.name = short_name(&entry).to_string();
                    }
                    LibraryLoadOutcome::SynthSample {
                        key: entry,
                        layer_idx,
                        sound: Arc::new(sound),
                        from_program,
                        ticket,
                        apply_preset,
                    }
                }
                Err(e) => LibraryLoadOutcome::Error(format!("NSMP4 decode error: {e}")),
            };
            let _ = tx.send(msg);
        });
    }

    /// Loads a standalone `.npno` or `.sfz` file (e.g., via CLI flag, file dialog or drag-and-drop)
    /// on a background thread.
    pub fn request_piano_file(&mut self, path: PathBuf, slot_b: bool) {
        let tx = self.result_tx.clone();
        let ticket = self.next_piano_ticket(slot_b);
        let key = path.display().to_string();
        let label = short_name(&key).to_string();
        self.pending_jobs += 1;
        self.status_message = format!("Decoding piano: {label}...");
        self.error_message = None;

        std::thread::spawn(move || {
            let msg = match decode_piano_file(&path) {
                Ok(mut sound) => {
                    if sound.name.is_empty() {
                        sound.name = label;
                    }
                    LibraryLoadOutcome::Piano {
                        key,
                        slot_b,
                        sound: Arc::new(sound),
                        from_program: false,
                        ticket,
                        from_preset: false,
                    }
                }
                Err(e) => LibraryLoadOutcome::Error(e),
            };
            let _ = tx.send(msg);
        });
    }

    /// Loads a standalone `.nsmp4` file (e.g., via CLI flag or drag-and-drop) on a background thread.
    pub fn request_sample_file(&mut self, path: PathBuf, layer_idx: usize) {
        let tx = self.result_tx.clone();
        let key = path.display().to_string();
        let label = short_name(&key).to_string();
        let layer_idx = layer_idx.min(2);
        let ticket = self.next_sample_ticket(layer_idx);
        self.pending_jobs += 1;
        self.status_message = format!("Decoding .nsmp4: {label}...");
        self.error_message = None;

        std::thread::spawn(move || {
            let msg = match std::fs::read(&path) {
                Ok(bytes) => match SynthSampleSound::from_nsmp4_bytes(&bytes) {
                    Ok(mut sound) => {
                        if sound.name.is_empty() {
                            sound.name = label;
                        }
                        LibraryLoadOutcome::SynthSample {
                            key,
                            layer_idx,
                            sound: Arc::new(sound),
                            from_program: false,
                            ticket,
                            apply_preset: true,
                        }
                    }
                    Err(e) => LibraryLoadOutcome::Error(format!("NSMP4 decode error: {e}")),
                },
                Err(e) => LibraryLoadOutcome::Error(format!("Failed to read .nsmp4: {e}")),
            };
            let _ = tx.send(msg);
        });
    }

    /// Loads in-memory bytes of `.ns4p`, `.npno`, or `.nsmp4` (e.g. browser/OS byte drag-and-drop).
    pub fn load_dropped_bytes(&mut self, filename_hint: &str, bytes: &[u8]) {
        let lower = filename_hint.to_ascii_lowercase();
        if lower.ends_with(".npno") {
            let slot_b = self.piano_slot_b;
            let ticket = self.next_piano_ticket(slot_b);
            match NpnoSound::from_npno_bytes(bytes) {
                Ok(sound) => {
                    let _ = self.result_tx.send(LibraryLoadOutcome::Piano {
                        key: filename_hint.to_string(),
                        slot_b,
                        sound: Arc::new(sound),
                        from_program: false,
                        ticket,
                        from_preset: false,
                    });
                }
                Err(e) => {
                    self.error_message = Some(format!("NPNO decode error: {e}"));
                }
            }
        } else if lower.ends_with(".nsmp4") {
            let layer_idx = self.synth_layer_idx.min(2);
            let ticket = self.next_sample_ticket(layer_idx);
            match SynthSampleSound::from_nsmp4_bytes(bytes) {
                Ok(sound) => {
                    let _ = self.result_tx.send(LibraryLoadOutcome::SynthSample {
                        key: filename_hint.to_string(),
                        layer_idx,
                        sound: Arc::new(sound),
                        from_program: false,
                        ticket,
                        apply_preset: true,
                    });
                }
                Err(e) => {
                    self.error_message = Some(format!("NSMP4 decode error: {e}"));
                }
            }
        } else {
            match CbinFile::parse(bytes).and_then(|c| c.decode_program()) {
                Ok(prog) => {
                    // The program is queued now: a normal sample decode requested before this
                    // point must not overwrite it, one requested after it still brings its
                    // preset (request order, not poll order).
                    self.invalidate_sample_presets();
                    let title = if prog.name.is_empty() {
                        short_name(filename_hint).to_string()
                    } else {
                        prog.name.clone()
                    };
                    let _ = self.result_tx.send(LibraryLoadOutcome::Program {
                        title,
                        program: Box::new(prog),
                    });
                }
                Err(e) => {
                    self.error_message = Some(format!("Failed to parse dropped file: {e}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_request_without_archive_reports_error_and_bad_drop_is_rejected() {
        let mut lib = BackupLibraryState::new();
        lib.request_piano_entry("Piano/x.npno");
        assert_eq!(
            lib.error_message.as_deref(),
            Some("Open an .ns4b archive first")
        );
        assert_eq!(lib.notices, vec![FwMessage::PianoNotFound]);
        lib.request_sample_entry("Samp Lib/x.nsmp4");
        assert_eq!(lib.notices[1], FwMessage::SampleNotFound);
        assert_eq!(lib.pending_jobs, 0);

        lib.error_message = None;
        lib.load_dropped_bytes("bad.npno", b"nope");
        assert!(lib
            .error_message
            .as_deref()
            .is_some_and(|m| m.starts_with("NPNO decode error")));
        lib.error_message = None;
        lib.load_dropped_bytes("bad.nsmp4", b"nope");
        assert!(lib
            .error_message
            .as_deref()
            .is_some_and(|m| m.starts_with("NSMP4 decode error")));
    }

    /// A temp directory holding `piano.sfz` and the 16-bit mono WAV it names.
    fn sfz_dir(sfz: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ns4-sfz-{}-{}", std::process::id(), sfz.len()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut w = b"RIFF".to_vec();
        w.extend(44u32.to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend([1, 0, 1, 0]);
        w.extend(48_000u32.to_le_bytes());
        w.extend(96_000u32.to_le_bytes());
        w.extend([2, 0, 16, 0]);
        w.extend(b"data");
        w.extend(8u32.to_le_bytes());
        w.extend([0, 64, 0, 192, 0, 64, 0, 192]);
        std::fs::write(dir.join("sub").join("a.wav"), w).unwrap();
        std::fs::write(dir.join("piano.sfz"), sfz).unwrap();
        dir
    }

    #[test]
    fn an_sfz_file_decodes_through_the_sfz_loader_with_backslash_paths() {
        let dir = sfz_dir("<region> sample=sub\\a.wav key=60\n");
        let snd = decode_piano_file(&dir.join("piano.sfz")).expect("SFZ loads");
        assert_eq!(snd.strokes.len(), 1);
        let err = decode_piano_file(&dir.join("sub").join("a.wav"))
            .err()
            .unwrap();
        assert!(err.starts_with("NPNO decode error"), "{err}");
        let err = decode_piano_file(&dir.join("missing.sfz")).err().unwrap();
        assert!(err.starts_with("SFZ load error"), "{err}");
        std::fs::remove_dir_all(dir).ok();
    }
}
