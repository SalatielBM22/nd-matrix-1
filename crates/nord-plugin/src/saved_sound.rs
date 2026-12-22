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
}

impl SavedPreset {
    fn of(preset: &SectionPreset, single: Option<LayerId>) -> Option<Self> {
        Some(Self {
            file: preset.to_file(0, 0, 0).ok()?.to_bytes(),
            single: single.map(|l| l as u8),
            scene_2: false,
        })
    }

    pub fn decode(&self) -> Option<(SectionPreset, Option<LayerId>)> {
        let single = self
            .single
            .and_then(|i| LayerId::ALL.get(usize::from(i)).copied());
        Some((SectionPreset::from_bytes(&self.file).ok()?, single))
    }
}

/// The slot a preset load covers, one bit each: a single layer, else its whole section.
pub fn preset_key(preset: &SectionPreset, single: Option<LayerId>) -> u32 {
    let section = match preset {
        SectionPreset::Organ(_) => 0,
        SectionPreset::Piano(_) => 1,
        SectionPreset::Synth(_) => 2,
    };
    single.map_or(LayerId::ALL.len() as u32 + section, |l| l as u32)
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

    /// Like `LoadedPresets::load`: a load replaces the earlier ones it covers.
    fn add_preset(&mut self, preset: &SectionPreset, single: Option<LayerId>) {
        let Some(new) = SavedPreset::of(preset, single) else {
            return;
        };
        self.presets.retain(|old| {
            let Some((kept, layer)) = old.decode() else {
                return false;
            };
            kept.section() != preset.section() || (single.is_some() && layer != single)
        });
        self.presets.push(new);
    }

    /// The change `job` makes to the saved sound, or `None` when it makes none. Encodes now, so
    /// the job can be moved into the queue before the change is applied.
    pub fn change_of(job: &LoadJob) -> Option<Change> {
        match job {
            LoadJob::Program(prog) => {
                let prog = prog.clone();
                Some(Box::new(move |s| s.set_program(&prog)))
            }
            LoadJob::Preset { preset, single } => {
                let (preset, single) = (preset.clone(), *single);
                Some(Box::new(move |s| s.add_preset(&preset, single)))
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
    fn each_preset_target_has_its_own_key() {
        let mut keys: Vec<u32> = LayerId::ALL
            .iter()
            .map(|&l| preset_key(&organ(1), Some(l)))
            .collect();
        keys.push(preset_key(&organ(1), None));
        keys.push(preset_key(&SectionPreset::Piano(Box::default()), None));
        keys.push(preset_key(&SectionPreset::Synth(Box::default()), None));
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }

    #[test]
    fn a_later_load_replaces_what_it_covers_and_a_program_replaces_all() {
        let mut s = SavedSound::default();
        s.add_preset(&organ(1), None);
        s.add_preset(&organ(2), None);
        assert_eq!(s.presets.len(), 1);
        s.banks[0] = Some("Pianos/a.npno".into());
        let jobs = through_json(&s).jobs();
        assert!(matches!(&jobs[..], [LoadJob::Preset { .. }]));
        s.set_program(&ProgramDecoded::default());
        assert!(s.presets.is_empty() && s.banks[0].is_none());
        assert!(SavedSound::change_of(&LoadJob::WaveBank(true)).is_none());
        SavedSound::change_of(&LoadJob::Unload).unwrap()(&mut s);
        assert!(s.is_empty());
    }

    #[test]
    fn a_damaged_block_is_left_out() {
        let s: SavedSound =
            serde_json::from_str(r#"{"presets":[{"file":[1,2,3],"single":null}],"future":true}"#)
                .unwrap();
        assert!(s.jobs().is_empty());
    }
}
