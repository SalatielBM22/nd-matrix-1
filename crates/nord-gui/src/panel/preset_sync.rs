//! Panel controls after a Preset Library load: the display state of one section follows the
//! preset, as `Stage4PanelState::apply_program` does for a whole program.
//!
//! The engine side is `Stage4Engine::load_section_preset` (`ProgramEdit::LoadPreset`).

use super::state::Stage4PanelState;
use nord_core::cbin::SectionPreset;
use nord_core::morph::LayerId;

impl Stage4PanelState {
    /// Mirrors a loaded preset onto the panel. `single` is the layer a single-layer preset went
    /// to (Piano A / B, Synth A / B / C); the shared panel controls follow layer A of a section.
    pub fn apply_section_preset(&mut self, preset: &SectionPreset, single: Option<LayerId>) {
        self.keep_preset_undo();
        self.pending_preset = Some((preset.clone(), single));
        // The preset's oscillator modes win over a sample picked before it.
        if matches!(preset, SectionPreset::Synth(_)) {
            match single {
                Some(LayerId::SynthB) => self.synth_sample_picks[0] = false,
                Some(LayerId::SynthC) => self.synth_sample_picks[1] = false,
                Some(_) => {}
                None => self.synth_sample_picks = [false; 2],
            }
        }
        match preset {
            SectionPreset::Organ(o) => {
                self.organ_a_active = o.layer_a_enabled;
                self.organ_b_active = o.layer_b_enabled;
                self.organ_a_level = o.layer_a_level;
                self.organ_b_level = o.layer_b_level;
                self.mirror_organ(o);
            }
            SectionPreset::Piano(p) => {
                match single {
                    Some(LayerId::PianoB) => {
                        self.piano_b_active = true;
                        self.piano_b_level = p.layer_a.level;
                        return;
                    }
                    Some(_) => self.piano_a_active = true,
                    None => {
                        self.piano_a_active = p.layer_a.enabled;
                        self.piano_b_active = p.layer_b.enabled;
                        self.piano_b_level = p.layer_b.level;
                    }
                }
                self.piano_a_level = p.layer_a.level;
                self.piano_cat = p.layer_a.category;
                self.piano_timbre = p.layer_a.timbre;
                self.piano_touch = p.layer_a.touch;
                self.string_res = p.layer_a.string_res;
                self.pedal_noise = p.layer_a.pedal_noise;
            }
            SectionPreset::Synth(s) => {
                // A single-layer load takes layer A of the file into the chosen layer.
                let layers = match single {
                    Some(id) => vec![(id, &s.layer_a, true)],
                    None => vec![
                        (LayerId::SynthA, &s.layer_a, s.layer_a.enabled),
                        (LayerId::SynthB, &s.layer_b, s.layer_b.enabled),
                        (LayerId::SynthC, &s.layer_c, s.layer_c.enabled),
                    ],
                };
                for (id, dec, on) in layers {
                    let (active, level) = match id {
                        LayerId::SynthB => (&mut self.synth_b_active, &mut self.synth_b_level),
                        LayerId::SynthC => (&mut self.synth_c_active, &mut self.synth_c_level),
                        _ => (&mut self.synth_a_active, &mut self.synth_a_level),
                    };
                    *active = on;
                    *level = dec.level;
                    // SAMPLE OPT follows the stored `kSmpDynamic` of the loaded layer (the engine
                    // took it with the preset), see `Stage4PanelState::apply_program`.
                    let idx = match id {
                        LayerId::SynthB => 1,
                        LayerId::SynthC => 2,
                        _ => 0,
                    };
                    self.synth_ui.layers[idx].sample_dyn =
                        dec.raw.map_or(0, |r| r.smp_dynamic.min(3));
                }
                if single.is_none() || single == Some(LayerId::SynthA) {
                    self.synth_osc_mode = s.layer_a.osc_mode;
                    self.synth_waveform = s.layer_a.waveform;
                    self.synth_filter_model = s.layer_a.filter_model;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::{PianoPresetDecoded, SynthPresetDecoded};
    use nord_core::organ::OrganModel;
    use nord_core::piano::PianoCategory;

    #[test]
    fn a_synth_preset_mirrors_its_stored_sample_dynamics_into_the_loaded_layers() {
        use nord_core::cbin::synth_raw::SynthLayerRaw;
        let raw = |v| {
            Some(SynthLayerRaw {
                smp_dynamic: v,
                ..Default::default()
            })
        };
        let mut d = SynthPresetDecoded::default();
        d.layer_a.raw = raw(2);
        d.layer_b.raw = raw(3);
        let preset = SectionPreset::Synth(Box::new(d));
        // a whole preset: every layer follows its own stored word, a layer without one is Natural
        let mut p = Stage4PanelState::default();
        p.synth_ui.layers[2].sample_dyn = 1;
        p.apply_section_preset(&preset, None);
        let dyns: Vec<u8> = p.synth_ui.layers.iter().map(|l| l.sample_dyn).collect();
        assert_eq!(dyns, [2, 3, 0]);
        // a single layer load takes layer A of the file into the chosen layer only
        let mut p = Stage4PanelState::default();
        p.apply_section_preset(&preset, Some(LayerId::SynthC));
        let dyns: Vec<u8> = p.synth_ui.layers.iter().map(|l| l.sample_dyn).collect();
        assert_eq!(dyns, [0, 0, 2]);
    }

    #[test]
    fn organ_preset_sets_model_bars_and_layer_flags() {
        let mut o = nord_core::cbin::OrganPresetDecoded::default();
        o.model = OrganModel::Vox;
        o.drawbars_a = [1; 9];
        o.layer_b_enabled = true;
        let mut p = Stage4PanelState::default();
        p.apply_section_preset(&SectionPreset::Organ(Box::new(o)), None);
        assert_eq!(p.organ_model, OrganModel::Vox);
        assert_eq!(p.organ_drawbars, [1; 9]);
        assert!(p.organ_a_active && p.organ_b_active);
    }

    #[test]
    fn single_piano_b_leaves_the_shared_controls_alone() {
        let mut d = PianoPresetDecoded::default();
        d.layer_a.category = PianoCategory::Clav;
        d.layer_a.level = 0.3;
        let preset = SectionPreset::Piano(Box::new(d));
        let mut p = Stage4PanelState {
            piano_cat: PianoCategory::Grand,
            ..Default::default()
        };
        p.apply_section_preset(&preset, Some(LayerId::PianoB));
        assert_eq!(p.piano_cat, PianoCategory::Grand);
        assert!(p.piano_b_active && (p.piano_b_level - 0.3).abs() < 1e-6);
        p.apply_section_preset(&preset, None);
        assert_eq!(p.piano_cat, PianoCategory::Clav);
    }

    #[test]
    fn single_synth_c_sets_only_that_layer() {
        let mut d = SynthPresetDecoded::default();
        d.layer_a.level = 0.4;
        let preset = SectionPreset::Synth(Box::new(d));
        let mut p = Stage4PanelState::default();
        let a_level = p.synth_a_level;
        p.apply_section_preset(&preset, Some(LayerId::SynthC));
        assert!(p.synth_c_active && (p.synth_c_level - 0.4).abs() < 1e-6);
        assert_eq!(p.synth_a_level, a_level);
    }
}
