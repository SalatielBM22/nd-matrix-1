//! The loaded sound as the host project stores it (TD-21): the program and Preset Library entries
//! as their packed CBIN files (which keep the raw bits the decoded structs do not serialize), and
//! the library entries of piano and sample banks chosen by hand. Sample audio is never stored.
//!
//! Built on the thread that sends a load (editor or library worker), never on the audio thread.

use crate::loader::LoadJob;
use nord_core::cbin::{CbinFile, ProgramDecoded, SectionPreset};
use nord_core::morph::LayerId;
use serde::{Deserialize, Serialize};

/// Bank slots: Piano A, Piano B, Synth A, B, C.
pub const BANKS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedProgram {
    pub name: String,
    /// The `.ns4p` file.
    pub file: Vec<u8>,
    /// Fields `pack` does not write (it keeps the stored bits, and a program built in memory has
    /// none).
    pub kb_zone: [u8; 7],
    pub synth_sustain: [bool; 3],
}

impl SavedProgram {
    fn of(prog: &ProgramDecoded) -> Option<Self> {
        let file = prog
            .to_cbin_file(prog.bank_index, prog.location_index)
            .ok()?;
        Some(Self {
            name: prog.name.clone(),
            file: file.to_bytes(),
            kb_zone: prog.global.kb_zone,
            synth_sustain: prog.global.synth_sustain,
        })
    }

    pub fn decode(&self) -> Option<ProgramDecoded> {
        let mut prog = CbinFile::parse(&self.file).ok()?.decode_program().ok()?;
        prog.name = self.name.clone();
        prog.global.kb_zone = self.kb_zone;
        prog.global.synth_sustain = self.synth_sustain;
        Some(prog)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPreset {
    /// The `.ns4o` / `.ns4n` / `.ns4y` file.
    pub file: Vec<u8>,
    /// Index in `LayerId::ALL` when the load went to one layer.
    pub single: Option<u8>,
    /// Loaded in Layer Scene II: a preset writes the switches of the scene it is loaded in.
    #[serde(default)]
    pub scene_2: bool,
    /// Banks picked by hand before this load, for the banks it writes: they stay only where the
    /// preset's own sound is not in the library.
    #[serde(default)]
    pub under: [Option<String>; BANKS],
}

/// For each bank (piano A / B, synth A / B / C): which of the preset's sound references, in the
/// same order, a load puts there, as the editor schedules it. One layer takes layer A of the file.
pub fn preset_targets(preset: &SectionPreset, single: Option<LayerId>) -> [Option<usize>; BANKS] {
    let mut targets = [None; BANKS];
    match preset {
        SectionPreset::Organ(_) => {}
        SectionPreset::Piano(p) => match single {
            Some(id) => targets[usize::from(id == LayerId::PianoB)] = Some(0),
            None => {
                targets[0] = p.layer_a.enabled.then_some(0);
                targets[1] = p.layer_b.enabled.then_some(1);
            }
        },
        SectionPreset::Synth(s) => match single {
            Some(id) => {
                let layer = usize::from(id as u8).saturating_sub(4);
                if let Some(slot) = targets.get_mut(2 + layer) {
                    *slot = Some(2);
                }
            }
            None => {
                let on = [s.layer_a.enabled, s.layer_b.enabled, s.layer_c.enabled];
                for (i, on) in on.into_iter().enumerate() {
                    targets[2 + i] = on.then_some(2 + i);
                }
            }
        },
    }
    targets
}

impl SavedPreset {
    fn of(preset: &SectionPreset, single: Option<LayerId>, scene_2: bool) -> Option<Self> {
        Some(Self {
            file: preset.to_file(0, 0, 0).ok()?.to_bytes(),
            single: single.map(|l| l as u8),
            scene_2,
            under: Default::default(),
        })
    }

    pub fn decode(&self) -> Option<(SectionPreset, Option<LayerId>)> {
        let single = self
            .single
            .and_then(|i| LayerId::ALL.get(usize::from(i)).copied());
        Some((SectionPreset::from_bytes(&self.file).ok()?, single))
    }
}

/// A change one queued load makes to the saved sound.
pub type Change = Box<dyn FnOnce(&mut SavedSound)>;

/// What was loaded: the program, the presets on top of it and the hand-picked banks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSound {
    pub program: Option<SavedProgram>,
    pub presets: Vec<SavedPreset>,
    /// Library entry of each bank chosen by hand; `None` follows the program.
    pub banks: [Option<String>; BANKS],
}

impl SavedSound {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn set_program(&mut self, prog: &ProgramDecoded) {
        *self = Self {
            program: SavedProgram::of(prog),
            ..Self::default()
        };
    }

    /// Like `LoadedPresets::load`: a whole-section load replaces its section, a single-layer load
    /// the same layer's load in the same Layer Scene.
    fn add_preset(&mut self, preset: &SectionPreset, single: Option<LayerId>, scene_2: bool) {
        let Some(mut new) = SavedPreset::of(preset, single, scene_2) else {
            return;
        };
        let mut carried: [Option<String>; BANKS] = Default::default();
        self.presets.retain(|old| {
            let Some((kept, layer)) = old.decode() else {
                return false;
            };
            let keep = kept.section() != preset.section()
                || (single.is_some() && (layer != single || old.scene_2 != scene_2));
            if !keep {
                for (slot, under) in carried.iter_mut().zip(&old.under) {
                    if under.is_some() {
                        slot.clone_from(under);
                    }
                }
            }
            keep
        });
        let targets = preset_targets(preset, single);
        for (i, under) in new.under.iter_mut().enumerate() {
            let picked = targets[i].and_then(|_| self.banks[i].take());
            *under = picked.or(carried[i].take());
        }
        self.presets.push(new);
    }

    /// The change `job` makes to the saved sound, or `None` when it makes none. Encodes now, so
    /// the job can be moved into the queue before the change is applied.
    pub fn change_of(job: &LoadJob, scene_2: bool) -> Option<Change> {
        match job {
            LoadJob::Program(prog) => {
                let prog = prog.clone();
                Some(Box::new(move |s| s.set_program(&prog)))
            }
            LoadJob::Preset { preset, single } => {
                let (preset, single) = (preset.clone(), *single);
                Some(Box::new(move |s| s.add_preset(&preset, single, scene_2)))
            }
            LoadJob::Unload => Some(Box::new(|s| *s = Self::default())),
            _ => None,
        }
    }

    /// The loads that put this sound into the engine, in order. A block that does not decode is
    /// left out.
    pub fn jobs(&self) -> Vec<LoadJob> {
        let program = self.program.as_ref().and_then(SavedProgram::decode);
        let presets = self.presets.iter().filter_map(SavedPreset::decode);
        program
            .map(|p| LoadJob::Program(Box::new(p)))
            .into_iter()
            .chain(presets.map(|(preset, single)| LoadJob::Preset {
                preset: Box::new(preset),
                single,
            }))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::OrganPresetDecoded;
    use nord_gui::library::{init_program, InitTarget};

    fn through_json(sound: &SavedSound) -> SavedSound {
        serde_json::from_str(&serde_json::to_string(sound).unwrap()).unwrap()
    }

    fn organ(drawbar: u8) -> SectionPreset {
        let mut organ = OrganPresetDecoded::default();
        organ.drawbars_a = [drawbar; 9];
        SectionPreset::Organ(Box::new(organ))
    }

    /// What the engine gets from the saved copy is what it got from the load.
    #[test]
    fn a_program_survives_the_round_trip() {
        let mut built = init_program(InitTarget::Synth(1));
        built.name = "Mine".into();
        built.global.synth_sustain = [false, true, false];
        built.organ.drawbars_a = [1, 2, 3, 4, 5, 6, 7, 8, 0];
        // Through a file, as every program the library or the editor opens is. One built in
        // memory is stored at file resolution (checked below).
        let prog = filed(&built);
        let mut sound = SavedSound::default();
        sound.set_program(&prog);
        let back = through_json(&sound).program.unwrap().decode().unwrap();
        let mut a = nord_core::engine::Stage4Engine::new(48_000.0);
        let mut b = nord_core::engine::Stage4Engine::new(48_000.0);
        a.apply_program(&prog);
        b.apply_program(&back);
        let template = ProgramDecoded::default();
        assert_eq!(a.export_program(&template), b.export_program(&template));
        assert_eq!(a.scene.scene_1_mask, b.scene.scene_1_mask);
        assert_eq!(a.pedals.sustped, b.pedals.sustped);
        assert_eq!(back.name, prog.name);

        sound.set_program(&built);
        let back = sound.program.unwrap().decode().unwrap();
        assert_eq!(back.organ.drawbars_a, built.organ.drawbars_a);
        assert_eq!(back.global.synth_sustain, built.global.synth_sustain);
        assert_eq!(back.global.scene_1_mask, built.global.scene_1_mask);
    }

    fn filed(prog: &ProgramDecoded) -> ProgramDecoded {
        let bytes = prog.to_cbin_file(1, 2).unwrap().to_bytes();
        CbinFile::parse(&bytes).unwrap().decode_program().unwrap()
    }

    #[test]
    fn a_later_load_replaces_what_it_covers_and_a_program_replaces_all() {
        let mut s = SavedSound::default();
        s.add_preset(&organ(1), None, false);
        s.add_preset(&organ(2), None, false);
        assert_eq!(s.presets.len(), 1);
        s.banks[0] = Some("Pianos/a.npno".into());
        let jobs = through_json(&s).jobs();
        assert!(matches!(&jobs[..], [LoadJob::Preset { .. }]));
        s.set_program(&ProgramDecoded::default());
        assert!(s.presets.is_empty() && s.banks[0].is_none());
        assert!(SavedSound::change_of(&LoadJob::WaveBank(true), false).is_none());
        SavedSound::change_of(&LoadJob::Unload, false).unwrap()(&mut s);
        assert!(s.is_empty());
    }

    #[test]
    fn a_single_layer_load_keeps_the_other_scenes_load() {
        let mut s = SavedSound::default();
        let layer = Some(LayerId::PianoA);
        let piano = SectionPreset::Piano(Box::default());
        s.add_preset(&piano, layer, false);
        s.add_preset(&piano, layer, true);
        s.add_preset(&piano, layer, true);
        assert_eq!(s.presets.len(), 2);
        s.add_preset(&piano, None, false);
        assert_eq!(s.presets.len(), 1);
    }

    #[test]
    fn a_damaged_block_is_left_out() {
        let s: SavedSound =
            serde_json::from_str(r#"{"presets":[{"file":[1,2,3],"single":null}],"future":true}"#)
                .unwrap();
        assert!(s.jobs().is_empty());
    }
}
