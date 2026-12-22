//! The block sync of the top-level parameters (layers, levels, organ, piano, synth), one function
//! per [`Group`](crate::program_hold::Group) so a loaded program can keep a group while the host
//! has not touched it (`program_hold.rs`, D218). Moved out of `params.rs` unchanged.

use crate::params::Stage4Params;
use crate::program_hold::Gate;
use nord_core::engine::Stage4Engine;
use nord_core::morph::LayerId;
use nord_core::organ::{OrganModel, RotarySpeed};
use nord_core::piano::{PianoCategory, PianoTimbre, VelocityTouch};
use nord_core::synth::SynthOscMode;

/// Engine mode of a `synth_osc_mode` value.
pub(crate) fn osc_mode(v: i32) -> SynthOscMode {
    match v {
        1 => SynthOscMode::Wavetable,
        2 => SynthOscMode::Fm,
        3 => SynthOscMode::Sample,
        _ => SynthOscMode::Analog,
    }
}

impl Stage4Params {
    fn set_mask_bit(mask: &mut u8, layer: LayerId, active: bool) {
        let bit = 1 << (layer as u8);
        if active {
            *mask |= bit;
        } else {
            *mask &= !bit;
        }
    }

    /// Scene switch, layer enables of the active scene, and the split points.
    pub(crate) fn sync_layers_and_splits(&self, engine: &mut Stage4Engine, g: Gate) {
        g.with(&self.layer_scene_ii, |v| engine.scene.scene_2_active = v);

        // Layer mask sync
        let target_mask = if self.layer_scene_ii.value() {
            &mut engine.scene.scene_2_mask
        } else {
            &mut engine.scene.scene_1_mask
        };
        g.with(&self.organ_a_enabled, |v| {
            Self::set_mask_bit(target_mask, LayerId::OrganA, v)
        });
        g.with(&self.organ_b_enabled, |v| {
            Self::set_mask_bit(target_mask, LayerId::OrganB, v)
        });
        g.with(&self.piano_a_enabled, |v| {
            Self::set_mask_bit(target_mask, LayerId::PianoA, v)
        });
        g.with(&self.piano_b_enabled, |v| {
            Self::set_mask_bit(target_mask, LayerId::PianoB, v)
        });
        g.with(&self.synth_a_enabled, |v| {
            Self::set_mask_bit(target_mask, LayerId::SynthA, v)
        });
        g.with(&self.synth_b_enabled, |v| {
            Self::set_mask_bit(target_mask, LayerId::SynthB, v)
        });
        g.with(&self.synth_c_enabled, |v| {
            Self::set_mask_bit(target_mask, LayerId::SynthC, v)
        });

        let notes = [&self.split_1_note, &self.split_2_note, &self.split_3_note];
        let crossfades = [
            &self.split_1_crossfade,
            &self.split_2_crossfade,
            &self.split_3_crossfade,
        ];
        for ((s, note), crossfade) in engine
            .split_router
            .splits
            .iter_mut()
            .zip(notes)
            .zip(crossfades)
        {
            g.with(&self.split_enabled, |v| s.enabled = v);
            g.with(note, |v| s.midi_note = v as u8);
            g.with(crossfade, |v| {
                s.crossfade = match v {
                    1 => nord_core::morph::CrossfadeWidth::Small,
                    2 => nord_core::morph::CrossfadeWidth::Large,
                    _ => nord_core::morph::CrossfadeWidth::Off,
                };
            });
        }
    }

    /// The master compressor and the seven layer levels, scaled by the master level.
    ///
    /// Without a loaded program every level is written from the host. After a load only the
    /// parameters the host moved are written (D328): a moved level replaces its own layer's
    /// level, a moved master level scales the other layers' stored levels by its change, and
    /// everything else keeps the program's value.
    pub(crate) fn sync_levels(&self, engine: &mut Stage4Engine) {
        use crate::program_hold::{level_layer_bit, LEVEL_COMPRESSOR, LEVEL_MASTER};
        let master_gain = self.master_level.value();
        let levels = [
            self.organ_a_level.value(),
            self.organ_b_level.value(),
            self.piano_a_level.value(),
            self.piano_b_level.value(),
            self.synth_a_level.value(),
            self.synth_b_level.value(),
            self.synth_c_level.value(),
        ];
        let Some(moved) = self.program_hold.levels_moved() else {
            engine.master_bus.compressor_amount = self.master_compressor.value();
            for (slot, level) in engine.layer_levels.iter_mut().zip(levels) {
                slot.base = level * master_gain;
            }
            return;
        };
        if moved & LEVEL_COMPRESSOR != 0 {
            engine.master_bus.compressor_amount = self.master_compressor.value();
        }
        for (i, (slot, level)) in engine.layer_levels.iter_mut().zip(levels).enumerate() {
            if moved & level_layer_bit(i) != 0 {
                slot.base = level * master_gain;
                continue;
            }
            // Each layer scales from the master level it was written at.
            let seen = self.program_hold.master_seen(i, master_gain);
            if moved & LEVEL_MASTER != 0 && master_gain != seen {
                slot.base *= if seen > 1e-4 {
                    master_gain / seen
                } else {
                    master_gain
                };
                self.program_hold.set_master_seen(i, master_gain);
            }
        }
    }

    /// Organ model, drawbars, percussion and rotary.
    pub(crate) fn sync_organ(&self, engine: &mut Stage4Engine, g: Gate) {
        g.with(&self.organ_model, |v| {
            let model = match v {
                1 => OrganModel::Vox,
                2 => OrganModel::Farfisa,
                3 => OrganModel::Pipe1,
                4 => OrganModel::Pipe2,
                _ => OrganModel::B3,
            };
            engine.organ_a.model = model;
            engine.organ_b.model = model;
        });

        let bars_a = [
            &self.drawbar_1_16,
            &self.drawbar_2_5_1_3,
            &self.drawbar_3_8,
            &self.drawbar_4_4,
            &self.drawbar_5_2_2_3,
            &self.drawbar_6_2,
            &self.drawbar_7_1_3_5,
            &self.drawbar_8_1_1_3,
            &self.drawbar_9_1,
        ];
        let bars_b = [
            &self.drawbar_b_1_16,
            &self.drawbar_b_2_5_1_3,
            &self.drawbar_b_3_8,
            &self.drawbar_b_4_4,
            &self.drawbar_b_5_2_2_3,
            &self.drawbar_b_6_2,
            &self.drawbar_b_7_1_3_5,
            &self.drawbar_b_8_1_1_3,
            &self.drawbar_b_9_1,
        ];
        for (layer, bars) in [(&mut engine.organ_a, bars_a), (&mut engine.organ_b, bars_b)] {
            for (slot, bar) in layer.drawbars.iter_mut().zip(bars) {
                g.with(bar, |v| *slot = v as u8);
            }
        }

        let a = &mut engine.organ_a;
        g.with(&self.organ_perc_enable, |v| a.percussion_enabled = v);
        g.with(&self.organ_perc_soft, |v| a.percussion_soft = v);
        g.with(&self.organ_perc_fast, |v| a.percussion_fast_decay = v);
        g.with(&self.organ_perc_third, |v| a.percussion_third_harmonic = v);

        for organ in [&mut engine.organ_a, &mut engine.organ_b] {
            g.with(&self.rotary_speed_fast, |v| {
                organ.rotary_speed = if v {
                    RotarySpeed::Fast
                } else {
                    RotarySpeed::Slow
                };
            });
            g.with(&self.rotary_drive, |v| organ.rotary_drive = v);
        }
    }

    /// Piano category, timbre, Touch (D169), string resonance and pedal noise.
    pub(crate) fn sync_piano(&self, engine: &mut Stage4Engine, g: Gate) {
        let cat = match self.piano_category.value() {
            1 => PianoCategory::Upright,
            2 => PianoCategory::Electric,
            3 => PianoCategory::Clav,
            4 => PianoCategory::Digital,
            5 => PianoCategory::Misc,
            _ => PianoCategory::Grand,
        };
        let timbre = match self.piano_timbre.value() {
            0 => PianoTimbre::Soft,
            2 => PianoTimbre::Bright,
            3 => PianoTimbre::Dyno1,
            4 => PianoTimbre::Dyno2,
            _ => PianoTimbre::Mid,
        };
        // The one global parameter replaces both layers' Touch only once the host moved it from
        // its value at the program load (D169); until then the per-layer program Touch plays.
        let touch = match self.piano_touch.value() {
            1 => VelocityTouch::Light,
            2 => VelocityTouch::Heavy,
            _ => VelocityTouch::Medium,
        };

        for piano in [&mut engine.piano_a, &mut engine.piano_b] {
            if g.open(&self.piano_category) {
                piano.category = cat;
            }
            if g.open(&self.piano_timbre) {
                piano.timbre = timbre;
            }
            if self.program_overrides.touch_overrides() {
                piano.touch = touch;
            }
            g.with(&self.piano_string_res, |v| {
                piano.string_resonance_enabled = v
            });
            g.with(&self.piano_pedal_noise, |v| piano.pedal_noise_enabled = v);
        }
    }

    /// Oscillator modes. Synth A takes `synth_osc_mode` with the Synth group. B and C take their
    /// own parameter with their own group, or follow the shared one (`0`) with the Synth group.
    /// Atomic loads only.
    pub(crate) fn sync_synth_layer_modes(
        &self,
        engine: &mut Stage4Engine,
        shared_runs: bool,
        b_runs: bool,
        c_runs: bool,
        g: Gate,
    ) {
        let shared = osc_mode(self.synth_osc_mode.value());
        let shared_moved = shared_runs && g.open(&self.synth_osc_mode);
        if shared_moved {
            engine.synth_a.osc_mode = shared;
        }
        for (own, runs, layer) in [
            (&self.synth_b_osc_mode, b_runs, &mut engine.synth_b),
            (&self.synth_c_osc_mode, c_runs, &mut engine.synth_c),
        ] {
            match own.value() {
                0 if shared_moved => layer.osc_mode = shared,
                v if v > 0 && runs && g.open(own) => layer.osc_mode = osc_mode(v - 1),
                _ => {}
            }
        }
    }

    /// The shared synth filter and envelope (all three layers).
    pub(crate) fn sync_synth(&self, engine: &mut Stage4Engine, g: Gate) {
        for s in [
            &mut engine.synth_a,
            &mut engine.synth_b,
            &mut engine.synth_c,
        ] {
            g.with(&self.synth_filter_cutoff, |v| s.cutoff_hz = v);
            g.with(&self.synth_filter_resonance, |v| s.resonance = v);
            g.with(&self.synth_filter_drive, |v| s.filter_drive = v);
            g.with(&self.synth_attack, |v| s.attack_sec = v);
            g.with(&self.synth_decay, |v| s.decay_sec = v);
            g.with(&self.synth_release, |v| s.release_sec = v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug::prelude::BoolParam;

    #[test]
    fn each_group_writes_its_engine_fields_from_the_host_values() {
        let p = Stage4Params::default();
        let mut e = Stage4Engine::new(48_000.0);
        e.synth_a.cutoff_hz = 1.0;
        e.organ_a.drawbars = [0; 9];
        e.layer_levels[0].base = 0.0;
        e.piano_a.timbre = PianoTimbre::Soft;
        e.split_router.splits[0].midi_note = 0;
        p.sync_synth(&mut e, Gate::OPEN);
        p.sync_organ(&mut e, Gate::OPEN);
        p.sync_levels(&mut e);
        p.sync_piano(&mut e, Gate::OPEN);
        p.sync_layers_and_splits(&mut e, Gate::OPEN);
        assert_eq!(e.synth_a.cutoff_hz, 2500.0);
        assert_eq!(e.organ_a.drawbars[0], 8);
        assert!((e.layer_levels[0].base - 0.64).abs() < 1e-5);
        assert_eq!(e.piano_a.timbre, PianoTimbre::Mid);
        assert_eq!(e.split_router.splits[0].midi_note, 53);
    }

    #[test]
    fn the_layer_enables_follow_the_active_scene() {
        let p = Stage4Params {
            layer_scene_ii: BoolParam::new("s", true),
            ..Stage4Params::default()
        };
        let mut e = Stage4Engine::new(48_000.0);
        e.scene.scene_1_mask = 0xFF;
        p.sync_layers_and_splits(&mut e, Gate::OPEN);
        assert!(e.scene.scene_2_active);
        assert_eq!(e.scene.scene_1_mask, 0xFF, "scene I is left alone");
    }
}
