//! Preset Library loads in the plugin: applying one on the audio thread and keeping it, so a
//! rebuilt engine gets it back. Nothing here allocates or frees on the audio thread.
//!
//! The project state keeps its own copy, by the same replacement rule (`saved_sound.rs`).

use crate::params::Stage4Params;
use crate::program_hold::{Driven, Gate, Group};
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
    /// Groups of this load the host drove (`ProgramHold::running`): a rebuild writes them again
    /// before the preset, so host edits outside what the preset writes survive.
    host: u32,
    /// The parameters of those groups the host drove: a held group writes only the moved ones.
    driven: Driven,
    /// The engine's Layer Scene I / II switches right before the load. A rebuild puts them back:
    /// the host's current values may belong to another scene.
    masks: [u8; 2],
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
        // A host move not synced yet would be held by this load and never reach the engine: write
        // the host's groups first. Only groups the load holds: the block sync writes the others,
        // and pedals act on edges, so they must not be written ahead of a replay.
        let held = groups(&preset, single) & !Group::Levels.bit();
        let host = params.program_hold.running() & held;
        params.program_overrides.observe(params);
        let driven = params.program_hold.driven(host);
        let gate = Gate::new(&params.program_hold);
        params.write_to_engine(engine, |g| host & g.bit() != 0, gate);
        let scene = engine.scene.scene_2_active;
        let masks = [engine.scene.scene_1_mask, engine.scene.scene_2_mask];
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
        // A dropped load's host groups move to the load that now takes its place in the order.
        let mut dropped = 0;
        let mut dropped_driven = Driven::default();
        for i in 0..SLOTS {
            let Some(kept) = self.slots[i].take() else {
                continue;
            };
            if kept.preset.section() == section
                && (single.is_none() || kept.single == single && kept.scene == scene)
            {
                dropped |= kept.host;
                dropped_driven.add(&kept.driven);
                bin.put(Garbage::Preset(kept.preset));
            } else {
                let mut driven = kept.driven;
                driven.add(&std::mem::take(&mut dropped_driven));
                self.slots[next] = Some(Kept {
                    host: kept.host | std::mem::take(&mut dropped),
                    driven,
                    ..kept
                });
                next += 1;
            }
        }
        let mut driven = driven;
        driven.add(&dropped_driven);
        match self.slots.get_mut(next) {
            Some(slot) => {
                *slot = Some(Kept {
                    preset,
                    single,
                    scene,
                    touch: touch_after,
                    host: host | dropped,
                    driven,
                    masks,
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
    pub fn restore(&self, engine: &mut Stage4Engine, params: &Stage4Params) {
        for kept in self.slots.iter().flatten() {
            let gate = Gate::replay(&params.program_hold, &kept.driven);
            params.write_to_engine(engine, |g| kept.host & g.bit() != 0, gate);
            [engine.scene.scene_1_mask, engine.scene.scene_2_mask] = kept.masks;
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
        let params = Arc::new(Stage4Params {
            layer_scene_ii: nih_plug::prelude::BoolParam::new("Layer Scene II", true),
            ..Default::default()
        });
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
        kept.restore(&mut fresh, &params);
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
        kept.restore(&mut fresh, &params);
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
        kept.restore(&mut fresh, &params);
        assert_eq!(fresh.scene.scene_1_mask, engine.scene.scene_1_mask);
        assert_eq!(fresh.scene.scene_2_mask, engine.scene.scene_2_mask);
    }

    /// Host Piano B on, then an Organ preset, then a host reset: the layer must stay on.
    #[test]
    fn host_edits_from_before_a_preset_survive_a_rebuild() {
        for loads in [1, 2] {
            let params = Arc::new(Stage4Params {
                piano_b_enabled: nih_plug::prelude::BoolParam::new("Piano B Active", true),
                ..Default::default()
            });
            params.program_hold.bind(&params);
            params.program_hold.hold(Group::PROGRAM);
            params.program_hold.set_test_value("piano_b_enabled", 0.5);
            let mut engine = Stage4Engine::new(48_000.0);
            params.sync_to_engine(&mut engine);
            let mut kept = LoadedPresets::default();
            // The second load replaces the first, and must keep what the first saw.
            for _ in 0..loads {
                let bin = Bin::inline();
                kept.load(organ(OrganModel::Vox), None, &mut engine, &params, &bin);
            }
            params.sync_to_engine(&mut engine);
            let mut fresh = Stage4Engine::new(48_000.0);
            kept.restore(&mut fresh, &params);
            params.sync_to_engine(&mut fresh);
            assert_eq!(
                fresh.scene.scene_1_mask, engine.scene.scene_1_mask,
                "{loads} loads"
            );
        }
    }

    fn piano_b_on() -> Arc<Stage4Params> {
        let params = Arc::new(Stage4Params {
            piano_b_enabled: nih_plug::prelude::BoolParam::new("Piano B Active", true),
            ..Default::default()
        });
        params.program_hold.bind(&params);
        params
    }

    fn load_organ(params: &Stage4Params, engine: &mut Stage4Engine) -> LoadedPresets {
        let mut kept = LoadedPresets::default();
        kept.load(organ(OrganModel::Vox), None, engine, params, &Bin::inline());
        kept
    }

    /// The host move and the load are drained in the same block, before the block sync.
    #[test]
    fn a_host_move_pending_at_a_load_reaches_the_live_engine() {
        let params = piano_b_on();
        params.program_hold.hold(Group::PROGRAM);
        params.program_hold.set_test_value("piano_b_enabled", 0.5);
        let mut engine = Stage4Engine::new(48_000.0);
        let kept = load_organ(&params, &mut engine);
        params.sync_to_engine(&mut engine);
        let mut fresh = Stage4Engine::new(48_000.0);
        kept.restore(&mut fresh, &params);
        params.sync_to_engine(&mut fresh);
        assert_ne!(engine.scene.scene_1_mask & (1 << LayerId::PianoB as u8), 0);
        assert_eq!(fresh.scene.scene_1_mask, engine.scene.scene_1_mask);
    }

    #[test]
    fn a_rebuild_keeps_the_switches_in_the_scene_of_the_load() {
        let params = piano_b_on();
        let mut engine = Stage4Engine::new(48_000.0);
        params.sync_to_engine(&mut engine);
        let kept = load_organ(&params, &mut engine);
        // The host selects Layer Scene II after the load.
        let later = Stage4Params {
            layer_scene_ii: nih_plug::prelude::BoolParam::new("Layer Scene II", true),
            ..Default::default()
        };
        let mut fresh = Stage4Engine::new(48_000.0);
        kept.restore(&mut fresh, &later);
        assert_eq!(fresh.scene.scene_1_mask, engine.scene.scene_1_mask);
    }

    #[test]
    fn a_rebuild_applies_a_held_foot_switch_after_the_replay() {
        let mut held = Stage4Params::default();
        held.pedals.foot_func = nih_plug::prelude::IntParam::new(
            "Foot Switch",
            2,
            nih_plug::prelude::IntRange::Linear { min: 0, max: 4 },
        );
        let params = piano_b_on();
        let mut engine = Stage4Engine::new(48_000.0);
        let kept = load_organ(&params, &mut engine);
        held.pedals.foot = nih_plug::prelude::BoolParam::new("Foot Switch Pedal", true);
        let mut fresh = Stage4Engine::new(48_000.0);
        kept.restore(&mut fresh, &held);
        held.sync_to_engine(&mut fresh);
        assert!(fresh.scene.scene_2_active, "Layer Scene toggle");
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
        kept.restore(&mut fresh, &params);
        assert_eq!(fresh.organ_a.model, OrganModel::Vox);

        kept.clear(&bin);
        assert_eq!(kept.slots.iter().flatten().count(), 0);
    }
}
