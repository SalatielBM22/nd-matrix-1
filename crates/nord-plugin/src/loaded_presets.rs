//! Preset Library loads in the plugin: applying one on the audio thread and keeping it, so a
//! rebuilt engine gets it back. Nothing here allocates or frees on the audio thread.
//!
//! The project state keeps its own copy, by the same replacement rule (`saved_sound.rs`).

use crate::params::Stage4Params;
use crate::program_hold::Group;
use nord_core::cbin::SectionPreset;
use nord_core::engine::Stage4Engine;
use nord_core::morph::LayerId;
use nord_core::piano::VelocityTouch;
use nord_gui::audio::garbage::{Bin, Garbage};

/// One kept load.
struct Kept {
    preset: Box<SectionPreset>,
    single: Option<LayerId>,
    /// The Layer Scene it was loaded in.
    scene: bool,
    /// Piano A / B Touch right after the load: one host value covers both layers, so the layer a
    /// single-layer load left alone may carry it.
    touch: [VelocityTouch; 2],
}

/// A whole-section load replaces its section and a single-layer load the same layer's load in the
/// same Layer Scene, so at most: Organ 1, Piano 1 + 2 layers x 2 scenes, Synth 1 + 3 x 2.
const SLOTS: usize = 13;

/// Parameter groups the engine's preset load writes in every section.
const SHARED: u32 = Group::Layers.bit()
    | Group::Levels.bit()
    | Group::Morph.bit()
    | Group::LayerFx.bit()
    | Group::LayerFxSelectors.bit()
    | Group::LayerFxExtra.bit()
    | Group::LayerFxSharing.bit()
    | Group::LayerFxVariation.bit();

/// Effect chain / level indices (organ A/B, piano A/B, synth A/B/C) a load writes, as a mask.
fn written_layers(preset: &SectionPreset, single: Option<LayerId>) -> u32 {
    match (preset, single) {
        (SectionPreset::Organ(_), _) => 0b000_0011,
        (_, Some(id)) => 1 << id as u32,
        (SectionPreset::Piano(_), None) => 0b000_1100,
        (SectionPreset::Synth(_), None) => 0b111_0000,
    }
}

/// The groups a load of `preset` holds, so the block sync leaves its values in place.
fn groups(preset: &SectionPreset, single: Option<LayerId>) -> u32 {
    // Synth B / C keep their oscillator mode in groups of their own.
    let modes = match single {
        Some(LayerId::SynthA) => 0,
        Some(LayerId::SynthB) => Group::SynthModeB.bit(),
        Some(LayerId::SynthC) => Group::SynthModeC.bit(),
        _ => Group::SynthModeB.bit() | Group::SynthModeC.bit(),
    };
    SHARED
        | match preset {
            SectionPreset::Organ(_) => {
                Group::Organ.bit()
                    | Group::OrganLayers.bit()
                    | Group::OrganLive.bit()
                    | Group::OrganExtra.bit()
            }
            SectionPreset::Piano(_) => {
                Group::Piano.bit() | Group::PianoLayers.bit() | Group::PianoExtra.bit()
            }
            SectionPreset::Synth(_) => {
                Group::Synth.bit()
                    | Group::SynthLayers.bit()
                    | Group::SynthMod.bit()
                    | Group::SynthGate.bit()
                    | Group::SynthPattern.bit()
                    | modes
            }
        }
}

/// Presets loaded since the last program, oldest first.
#[derive(Default)]
pub struct LoadedPresets {
    slots: [Option<Kept>; SLOTS],
}

impl LoadedPresets {
    /// Applies `preset` to the engine, holds its groups and keeps it.
    pub fn load(
        &mut self,
        preset: Box<SectionPreset>,
        single: Option<LayerId>,
        engine: &mut Stage4Engine,
        params: &Stage4Params,
        bin: &Bin,
    ) {
        let scene = engine.scene.scene_2_active;
        engine.load_section_preset(&preset, single);
        let touch_after = [engine.piano_a.touch, engine.piano_b.touch];
        let written = written_layers(&preset, single);
        let touch = matches!(*preset, SectionPreset::Piano(_));
        params
            .program_overrides
            .rebaseline_written(params, touch, written);
        params
            .program_hold
            .hold_keeping_levels(groups(&preset, single), written);
        // A whole-section load writes both scenes' switches, so it covers every earlier load of the
        // section; a single-layer load writes only the active scene's.
        let section = preset.section();
        let mut next = 0;
        for i in 0..SLOTS {
            let Some(kept) = self.slots[i].take() else {
                continue;
            };
            if kept.preset.section() == section
                && (single.is_none() || kept.single == single && kept.scene == scene)
            {
                bin.put(Garbage::Preset(kept.preset));
            } else {
                self.slots[next] = Some(kept);
                next += 1;
            }
        }
        match self.slots.get_mut(next) {
            Some(slot) => {
                *slot = Some(Kept {
                    preset,
                    single,
                    scene,
                    touch: touch_after,
                })
            }
            None => bin.put(Garbage::Preset(preset)),
        }
    }

    /// Drops them all: a program load or Unload replaces the whole sound.
    pub fn clear(&mut self, bin: &Bin) {
        for kept in self.slots.iter_mut().filter_map(Option::take) {
            bin.put(Garbage::Preset(kept.preset));
        }
    }

    /// Applies them again, in order, to a freshly built engine.
    pub fn restore(&self, engine: &mut Stage4Engine) {
        for kept in self.slots.iter().flatten() {
            // A preset writes the active scene's switches: replay it in the scene it saw.
            engine.scene.scene_2_active = kept.scene;
            engine.load_section_preset(&kept.preset, kept.single);
            if matches!(*kept.preset, SectionPreset::Piano(_)) {
                [engine.piano_a.touch, engine.piano_b.touch] = kept.touch;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::OrganPresetDecoded;
    use nord_core::organ::OrganModel;
    use std::sync::Arc;

    fn organ(model: OrganModel) -> Box<SectionPreset> {
        let mut o = OrganPresetDecoded::default();
        o.model = model;
        o.drawbars_a = [1, 2, 3, 4, 5, 6, 7, 8, 0];
        Box::new(SectionPreset::Organ(Box::new(o)))
    }

    #[test]
    fn a_synth_preset_holds_the_oscillator_mode_of_the_layers_it_writes() {
        let synth = SectionPreset::Synth(Box::default());
        let held = |single| {
            let bits = groups(&synth, single);
            [Group::SynthModeB, Group::SynthModeC].map(|g| bits & g.bit() != 0)
        };
        assert_eq!(held(None), [true, true]);
        assert_eq!(held(Some(LayerId::SynthA)), [false, false]);
        assert_eq!(held(Some(LayerId::SynthB)), [true, false]);
        assert_eq!(held(Some(LayerId::SynthC)), [false, true]);
    }

    #[test]
    fn a_rebuild_replays_in_the_scene_of_the_load_and_keeps_other_levels() {
        let params = Arc::new(Stage4Params::default());
        params.program_hold.bind(&params);
        let mut engine = Stage4Engine::new(48_000.0);
        engine.scene.scene_2_active = true;
        let mut kept = LoadedPresets::default();
        kept.load(
            organ(OrganModel::Vox),
            None,
            &mut engine,
            &params,
            &Bin::inline(),
        );
        let mut fresh = Stage4Engine::new(48_000.0);
        kept.restore(&mut fresh);
        assert!(fresh.scene.scene_2_active);
        assert_eq!(fresh.scene.scene_2_mask, engine.scene.scene_2_mask);
        // The host still drives the levels the preset did not write.
        let moved = params.program_hold.levels_moved().unwrap();
        use crate::program_hold::level_layer_bit;
        assert_eq!(moved & level_layer_bit(0), 0, "written by the preset");
        assert_ne!(moved & level_layer_bit(2), 0, "piano A stays the host's");
    }

    #[test]
    fn a_single_layer_piano_load_keeps_the_other_layers_touch_through_a_rebuild() {
        let params = Arc::new(Stage4Params::default());
        params.program_hold.bind(&params);
        let mut engine = Stage4Engine::new(48_000.0);
        engine.piano_a.touch = VelocityTouch::Heavy;
        let mut kept = LoadedPresets::default();
        kept.load(
            Box::new(SectionPreset::Piano(Box::default())),
            Some(LayerId::PianoB),
            &mut engine,
            &params,
            &Bin::inline(),
        );
        let mut fresh = Stage4Engine::new(48_000.0);
        kept.restore(&mut fresh);
        assert_eq!(fresh.piano_a.touch, VelocityTouch::Heavy);
        assert_eq!(fresh.piano_b.touch, engine.piano_b.touch);
    }

    #[test]
    fn a_layer_loaded_in_both_scenes_is_on_in_both_after_a_rebuild() {
        let params = Arc::new(Stage4Params::default());
        params.program_hold.bind(&params);
        let mut engine = Stage4Engine::new(48_000.0);
        let mut kept = LoadedPresets::default();
        for scene_2 in [false, true] {
            engine.scene.scene_2_active = scene_2;
            kept.load(
                Box::new(SectionPreset::Synth(Box::default())),
                Some(LayerId::SynthB),
                &mut engine,
                &params,
                &Bin::inline(),
            );
        }
        let mut fresh = Stage4Engine::new(48_000.0);
        kept.restore(&mut fresh);
        assert_eq!(fresh.scene.scene_1_mask, engine.scene.scene_1_mask);
        assert_eq!(fresh.scene.scene_2_mask, engine.scene.scene_2_mask);
    }

    #[test]
    fn a_preset_survives_the_block_sync_and_a_rebuild() {
        let params = Arc::new(Stage4Params::default());
        params.program_hold.bind(&params);
        let mut engine = Stage4Engine::new(48_000.0);
        let mut kept = LoadedPresets::default();
        let bin = Bin::inline();
        kept.load(organ(OrganModel::B3), None, &mut engine, &params, &bin);
        kept.load(organ(OrganModel::Vox), None, &mut engine, &params, &bin);
        assert_eq!(kept.slots.iter().flatten().count(), 1, "replaced");
        params.sync_to_engine(&mut engine);
        assert_eq!(engine.organ_a.model, OrganModel::Vox);
        assert_eq!(engine.organ_a.drawbars, [1, 2, 3, 4, 5, 6, 7, 8, 0]);
        assert!(params.program_hold.runs(Group::Piano), "other sections");

        let mut fresh = Stage4Engine::new(48_000.0);
        kept.restore(&mut fresh);
        assert_eq!(fresh.organ_a.model, OrganModel::Vox);

        kept.clear(&bin);
        assert_eq!(kept.slots.iter().flatten().count(), 0);
    }
}
