//! Program-entry loading from an opened `.ns4b` archive.

use super::BackupLibraryState;
use crate::audio::{AudioCommand, AudioHandle};
use crate::panel::FwMessage;
use crate::panel::Stage4PanelState;
use nord_core::cbin::{CbinFile, ProgramDecoded, ProgramSoundRefs};
use nord_core::synth::SynthOscMode;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

impl BackupLibraryState {
    /// Formats a flat program slot (`bank * 64 + loc`) as `(hardware_label, numeric_code)`,
    /// e.g. `("A:37", "137")` (Bank A = 1, Page 3, Slot 7).
    pub fn format_program_slot(flat: u16) -> (String, String) {
        let bank_idx = (flat / 64) as u8;
        let loc = flat % 64;
        let page = (loc / 8) + 1;
        let slot = (loc % 8) + 1;
        let bank_char = (b'A' + bank_idx.min(25)) as char;
        let bank_num = bank_idx + 1;
        (
            format!("{bank_char}:{page}{slot}"),
            format!("{bank_num}{page}{slot}"),
        )
    }

    /// Returns `(hardware_label, numeric_code)` such as `("A:37", "137")` for `entry_name`
    /// when it has a hardware slot in the primary backup.
    pub fn program_slot_label(&self, entry_name: &str) -> Option<(String, String)> {
        self.slot_of(entry_name).map(Self::format_program_slot)
    }

    /// Returns all program entries ordered by hardware slot (`A:11`..`H:88`) first,
    /// followed by any merged-bank or unslotted programs.
    pub fn ordered_program_entries(&self) -> Vec<String> {
        if self.program_slots.is_empty() {
            return self.programs.clone();
        }
        let mut slots = self.program_slots.clone();
        slots.sort_by_key(|(s, _)| *s);
        let mut ordered: Vec<String> = slots.into_iter().map(|(_, n)| n).collect();
        for name in &self.programs {
            if !ordered.iter().any(|e| e == name) {
                ordered.push(name.clone());
            }
        }
        ordered
    }

    /// Flat location (bank * 64 + location) of `entry_name` in the primary backup, `None` for an
    /// entry of a merged bank or one without a location.
    fn slot_of(&self, entry_name: &str) -> Option<u16> {
        if self.origin.contains_key(entry_name) {
            return None;
        }
        self.program_slots
            .iter()
            .find(|(_, n)| n == entry_name)
            .map(|(l, _)| *l)
    }

    /// The flat location of the last program loaded from the primary backup, once.
    pub fn take_loaded_slot(&mut self) -> Option<u16> {
        self.loaded_slot.take()
    }

    /// Records a bank picked by hand. Only the primary backup's entries: a merged bank's key
    /// does not resolve after a restart.
    pub(super) fn note_picked_bank(&mut self, slot: usize, entry: &str) {
        if !self.origin.contains_key(entry) {
            if let Some(picked) = self.picked_banks.get_mut(slot) {
                *picked = Some(entry.to_string());
            }
        }
    }

    /// The entries of the banks picked by hand since the last call.
    pub fn take_picked_banks(&mut self) -> [Option<String>; 5] {
        std::mem::take(&mut self.picked_banks)
    }

    /// Transmits Bank Select + Program Change for the program just loaded from a library slot
    /// (PC menu item, manual p.57), unless a received Program Change selected it.
    fn announce_program_change(&mut self, panel: &mut Stage4PanelState, audio: &AudioHandle) {
        let Some(slot) = self.loaded_slot else {
            return;
        };
        if panel.program_ui.quiet_pc.take() == Some(slot) {
            return;
        }
        let (bank_msb, bank_lsb, program) =
            crate::panel::bay_program::host_requests::pc_for_index(slot);
        audio.send_command(AudioCommand::SendProgramChange {
            bank_msb,
            bank_lsb,
            program,
        });
    }

    /// Reads and applies a `.ns4p` program entry from the currently opened `.ns4b` archive,
    /// automatically resolving and scheduling matching `.npno` and `.nsmp4` banks.
    pub fn load_program_entry(
        &mut self,
        entry_name: &str,
        panel: &mut Stage4PanelState,
        audio: &AudioHandle,
    ) {
        self.invalidate_sample_presets();
        let Some((path, archive, real)) = self.source_of(entry_name) else {
            self.error_message = Some("Open an .ns4b archive first".to_string());
            return;
        };
        let owner = self.bank_of(entry_name);
        let res = File::open(&path)
            .map_err(|e| format!("{e}"))
            .and_then(|f| {
                let mut r = BufReader::new(f);
                archive
                    .read_entry(&mut r, &real)
                    .map_err(|e| format!("{e}"))
            })
            .and_then(|bytes| {
                CbinFile::parse(&bytes)
                    .and_then(|c| c.decode_program())
                    .map_err(|e| format!("{e}"))
            });

        match res {
            Ok(mut prog) => {
                let refs = self.resolve_refs(owner, |a| a.resolve_program_sounds(&prog));
                self.notices.extend(missing_sounds(&prog, &refs));
                let active_mask = prog.global.scene_1_mask | prog.global.scene_2_mask;
                let piano_jobs = [
                    (false, prog.piano.layer_a.enabled, 2u8, refs.piano_a),
                    (true, prog.piano.layer_b.enabled, 3u8, refs.piano_b),
                ];
                let synth_jobs = [
                    (0usize, prog.synth.layer_a.enabled, 4u8, refs.synth_a),
                    (1usize, prog.synth.layer_b.enabled, 5u8, refs.synth_b),
                    (2usize, prog.synth.layer_c.enabled, 6u8, refs.synth_c),
                ];

                let stem = Path::new(entry_name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Program");
                let is_generic = prog.name.is_empty()
                    || prog.name == "Nord Stage 4 Program"
                    || prog.name.ends_with(" Program");
                if is_generic {
                    prog.name = stem.to_string();
                }
                panel.apply_program(&prog);
                self.loaded_slot = self.slot_of(entry_name);
                audio.send_command(AudioCommand::LoadProgram(Box::new(prog)));
                self.announce_program_change(panel, audio);

                let mut resolved_count = 0usize;
                for (slot_b, enabled, bit, entry_opt) in piano_jobs {
                    let needed = enabled || active_mask == 0 || (active_mask & (1 << bit)) != 0;
                    if needed {
                        if let Some(entry) = entry_opt {
                            resolved_count += 1;
                            self.schedule_piano_entry(&entry, slot_b, true);
                        }
                    }
                }
                for (layer_idx, enabled, bit, entry_opt) in synth_jobs {
                    let needed = enabled || active_mask == 0 || (active_mask & (1 << bit)) != 0;
                    if needed {
                        if let Some(entry) = entry_opt {
                            resolved_count += 1;
                            self.schedule_sample_entry(&entry, layer_idx, true, false);
                        }
                    }
                }

                self.error_message = None;
                self.status_message = if resolved_count > 0 {
                    format!("Program: {stem} (+{resolved_count} resolved sample banks)")
                } else {
                    format!("Program: {stem}")
                };
                if self.auto_close_on_load {
                    self.drawer_open = false;
                }
            }
            Err(err) => {
                self.error_message = Some(format!("Failed to load '{entry_name}': {err}"));
            }
        }
    }
}

/// The firmware's `Piano not found` / `Sample not found` for the layers of `prog` whose sound the
/// archive does not hold (at most one message of each kind).
///
/// ASSUMED: shown when an enabled piano layer, or an enabled synth layer in Sample mode, has no
/// archive entry for its name hash / sample id; the trigger inside the firmware is not traced.
fn missing_sounds(prog: &ProgramDecoded, refs: &ProgramSoundRefs) -> Vec<FwMessage> {
    let synth = [
        (&prog.synth.layer_a, &refs.synth_a),
        (&prog.synth.layer_b, &refs.synth_b),
        (&prog.synth.layer_c, &refs.synth_c),
    ];
    let mut out = Vec::new();
    if (prog.piano.layer_a.enabled && refs.piano_a.is_none())
        || (prog.piano.layer_b.enabled && refs.piano_b.is_none())
    {
        out.push(FwMessage::PianoNotFound);
    }
    if synth
        .iter()
        .any(|(l, r)| l.enabled && l.osc_mode == SynthOscMode::Sample && r.is_none())
    {
        out.push(FwMessage::SampleNotFound);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::support::build_synthetic_zip_stored;
    use super::*;
    use nord_core::cbin::ProgramDecoded;
    use nord_core::piano::NpnoSound;
    use nord_core::synth::{SynthOscMode, SynthSampleSound};
    use std::sync::Arc;

    #[test]
    fn missing_sounds_name_the_layers_the_archive_lacks() {
        let mut prog = ProgramDecoded::default();
        prog.piano.layer_a.enabled = false;
        prog.piano.layer_b.enabled = false;
        prog.synth.layer_a.enabled = false;
        prog.synth.layer_b.enabled = false;
        prog.synth.layer_c.enabled = false;
        let none = ProgramSoundRefs::default();
        assert!(missing_sounds(&prog, &none).is_empty(), "nothing enabled");
        prog.piano.layer_b.enabled = true;
        assert_eq!(missing_sounds(&prog, &none), vec![FwMessage::PianoNotFound]);
        let found = ProgramSoundRefs {
            piano_b: Some("Piano/x.npno".into()),
            ..Default::default()
        };
        assert!(missing_sounds(&prog, &found).is_empty());
        prog.synth.layer_c.enabled = true;
        assert!(
            missing_sounds(&prog, &found).is_empty(),
            "a waveform layer needs no sample"
        );
        prog.synth.layer_c.osc_mode = SynthOscMode::Sample;
        assert_eq!(
            missing_sounds(&prog, &found),
            vec![FwMessage::SampleNotFound]
        );
    }

    #[test]
    fn test_library_load_program_auto_resolves_piano_and_sample() {
        let piano_stem = "Astoria Grand Lrg 6.1";
        let sample_stem = "Ac Guitar Finger_ST Mart 4.1";
        let mut prog = ProgramDecoded {
            name: "Auto Resolve".to_string(),
            ..Default::default()
        };
        prog.global.scene_1_mask = (1 << 2) | (1 << 4);
        prog.piano.layer_a.enabled = true;
        prog.piano.layer_a.name_hash = nord_core::cbin::nord_name_hash(piano_stem);
        prog.synth.layer_a.enabled = true;
        prog.synth.layer_a.osc_mode = SynthOscMode::Sample;
        prog.synth.layer_a.sample_id = nord_core::cbin::nord_name_hash(sample_stem);
        let prog_bytes = prog.to_cbin_file(0, 0).expect("to_cbin_file").to_bytes();
        let meta = b"<backup file_version=\"1\" backup_format_version=\"1\" product_id=\"46\" product_version=\"166\" product_build=\"2934\" manager_version=\"786\" manager_build=\"1234\"/>";

        let zip_bytes = build_synthetic_zip_stored(&[
            ("meta.xml", meta),
            ("Program/Bank A/Auto Resolve.ns4p", &prog_bytes),
            (
                "Piano/Grand/Astoria Grand Lrg 6.1.npno",
                b"invalid-or-cached",
            ),
            (
                "Samp Lib/Guitar/Ac Guitar Finger_ST Mart 4.1.nsmp4",
                b"invalid-or-cached",
            ),
        ]);
        let mut tmp_path = std::env::temp_dir();
        tmp_path.push(format!(
            "ns4_gui_autoresolve_test_{}.ns4b",
            std::process::id()
        ));
        std::fs::write(&tmp_path, &zip_bytes).expect("write temp ns4b");

        let mut lib = BackupLibraryState::new();
        lib.open_backup_path(&tmp_path).expect("open backup");
        // Seed caches so worker spawns aren't racing on synthetic non-CBIN payloads
        lib.piano_cache.insert(
            "Piano/Grand/Astoria Grand Lrg 6.1.npno".to_string(),
            Arc::new(NpnoSound::new_synthetic(
                piano_stem,
                60,
                &[0.1, -0.1],
                48000.0,
            )),
        );
        lib.sample_cache.insert(
            "Samp Lib/Guitar/Ac Guitar Finger_ST Mart 4.1.nsmp4".to_string(),
            Arc::new(SynthSampleSound::new_synthetic(
                sample_stem,
                60,
                &[0.2, -0.2],
                48000.0,
                None,
                0,
            )),
        );

        let (audio_handle, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        lib.drawer_open = true;
        lib.load_program_entry(
            "Program/Bank A/Auto Resolve.ns4p",
            &mut panel,
            &audio_handle,
        );
        assert!(lib.status_message.contains("+2 resolved sample banks"));
        assert!(
            !lib.drawer_open,
            "drawer should auto-close after loading a program by default"
        );
        lib.drawer_open = true;
        lib.auto_close_on_load = false;
        lib.load_program_entry(
            "Program/Bank A/Auto Resolve.ns4p",
            &mut panel,
            &audio_handle,
        );
        assert!(
            lib.drawer_open,
            "drawer should remain open when auto_close_on_load is disabled"
        );

        lib.poll_results(&mut panel, &audio_handle);
        assert_eq!(panel.loaded_piano_name.as_deref(), Some(piano_stem));
        assert_eq!(panel.loaded_sample_name.as_deref(), Some(sample_stem));
        let cmds: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(cmds
            .iter()
            .any(|c| matches!(c, AudioCommand::LoadProgram(_))));
        assert!(cmds.iter().any(|c| matches!(
            c,
            AudioCommand::LoadPianoSound {
                slot_b: false,
                sound: Some(_)
            }
        )));
        assert!(cmds.iter().any(|c| matches!(
            c,
            AudioCommand::LoadSynthSample {
                layer_idx: 0,
                sound: Some(_)
            }
        )));

        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    fn hand_picked_banks_are_taken_once() {
        let mut lib = BackupLibraryState::new();
        lib.note_picked_bank(1, "Pianos/b.npno");
        lib.note_picked_bank(9, "out of range");
        assert_eq!(
            lib.take_picked_banks(),
            [None, Some("Pianos/b.npno".into()), None, None, None]
        );
        assert_eq!(lib.take_picked_banks(), <[Option<String>; 5]>::default());
    }

    #[test]
    fn the_location_of_a_primary_entry_is_found_once_and_merged_banks_have_none() {
        let mut lib = BackupLibraryState::new();
        lib.program_slots = vec![
            (65, "Program/B11.ns4p".into()),
            (0, "Program/A11.ns4p".into()),
        ];
        lib.origin
            .insert("Program/Merged.ns4p".into(), (1, "Program/A11.ns4p".into()));
        assert_eq!(lib.slot_of("Program/B11.ns4p"), Some(65));
        assert_eq!(lib.slot_of("Program/Merged.ns4p"), None);
        assert_eq!(lib.slot_of("Program/none.ns4p"), None);
        lib.loaded_slot = lib.slot_of("Program/A11.ns4p");
        assert_eq!(lib.take_loaded_slot(), Some(0));
        assert_eq!(lib.take_loaded_slot(), None);
    }
}
