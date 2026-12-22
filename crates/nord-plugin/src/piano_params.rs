//! Per-layer Piano parameters that the panel exposes but the original shared
//! block lacked (Phase 6b B9c, `ns4-h7he`): SOFT RELEASE, UNISON, DYN COMP and
//! OCTAVE SHIFT (manual p.23-26).
//!
//! IDs are additive: `pianox_<name>_1` (Piano A) and `pianox_<name>_2` (Piano B).

use nih_plug::prelude::*;
use nord_core::engine::Stage4Engine;
use nord_core::piano::{PianoCategory, PianoTimbre, VelocityTouch};

/// Number of piano layers (A and B).
pub const PIANO_LAYERS: usize = 2;

/// Parameters of one piano layer.
#[derive(Params)]
pub struct PianoLayerParams {
    /// Longer, softer release (manual p.25).
    #[id = "soft_release"]
    pub soft_release: BoolParam,
    /// Unison 0 = Off, 1..=3 (manual p.26).
    #[id = "unison"]
    pub unison: IntParam,
    /// Dynamic compression 0 = Off, 1..=3 (manual p.25).
    #[id = "dyn_comp"]
    pub dyn_comp: IntParam,
    /// Octave shift in octaves, `-2..=2` (engine range; manual p.23).
    #[id = "octave"]
    pub octave: IntParam,
    /// PIANO SELECT type override of this layer: `-1` follows the global `piano_category`,
    /// `0..=5` Grand, Upright, Electric, Clav, Digital, Misc (the Modern UI edits one layer).
    #[id = "type"]
    pub category: IntParam,
    /// TIMBRE override: `-1` follows `piano_timbre`, `0..=4` Soft, Mid, Bright, Dyno1, Dyno2.
    #[id = "timbre"]
    pub timbre: IntParam,
    /// KB TOUCH override: `-1` follows `piano_touch`, `0..=2` Med, Light, Heavy.
    #[id = "touch"]
    pub touch: IntParam,
    /// TIMBRE Neutral (off) of this layer, which `piano_timbre` cannot express; wins over
    /// `timbre` while on (D1187).
    #[id = "neutral"]
    pub neutral: BoolParam,
}

impl Default for PianoLayerParams {
    fn default() -> Self {
        Self {
            soft_release: BoolParam::new("Soft Release", false),
            unison: IntParam::new("Unison", 0, IntRange::Linear { min: 0, max: 3 }),
            dyn_comp: IntParam::new("Dyn Comp", 0, IntRange::Linear { min: 0, max: 3 }),
            octave: IntParam::new("Octave Shift", 0, IntRange::Linear { min: -2, max: 2 }),
            category: IntParam::new("Type Override", -1, IntRange::Linear { min: -1, max: 5 }),
            timbre: IntParam::new("Timbre Override", -1, IntRange::Linear { min: -1, max: 4 }),
            touch: IntParam::new("Touch Override", -1, IntRange::Linear { min: -1, max: 2 }),
            neutral: BoolParam::new("Timbre Neutral", false),
        }
    }
}

/// Override index of `category` to a type; `None` (`-1`) follows the global parameter.
pub fn category_from_index(i: i32) -> Option<PianoCategory> {
    Some(match i {
        0 => PianoCategory::Grand,
        1 => PianoCategory::Upright,
        2 => PianoCategory::Electric,
        3 => PianoCategory::Clav,
        4 => PianoCategory::Digital,
        5 => PianoCategory::Misc,
        _ => return None,
    })
}

/// Override index of `timbre`; same numbering as the global `piano_timbre`.
pub fn timbre_from_index(i: i32) -> Option<PianoTimbre> {
    Some(match i {
        0 => PianoTimbre::Soft,
        1 => PianoTimbre::Mid,
        2 => PianoTimbre::Bright,
        3 => PianoTimbre::Dyno1,
        4 => PianoTimbre::Dyno2,
        _ => return None,
    })
}

/// Override index of `touch`; same numbering as the global `piano_touch`.
pub fn touch_from_index(i: i32) -> Option<VelocityTouch> {
    Some(match i {
        0 => VelocityTouch::Medium,
        1 => VelocityTouch::Light,
        2 => VelocityTouch::Heavy,
        _ => return None,
    })
}

/// Both piano layers.
#[derive(Params)]
pub struct PianoLayerBank {
    #[nested(array, group = "Piano Layer")]
    pub layers: [PianoLayerParams; PIANO_LAYERS],
}

impl Default for PianoLayerBank {
    fn default() -> Self {
        Self {
            layers: std::array::from_fn(|_| PianoLayerParams::default()),
        }
    }
}

impl PianoLayerBank {
    /// Copy every value into the engine (no allocation; audio-thread safe).
    /// `applies` says whether an override id is the host's right now (D1187).
    pub fn sync_to_engine(&self, engine: &mut Stage4Engine, applies: impl Fn(&str) -> bool) {
        const IDS: [[&str; 4]; PIANO_LAYERS] = [
            [
                "pianox_type_1",
                "pianox_timbre_1",
                "pianox_touch_1",
                "pianox_neutral_1",
            ],
            [
                "pianox_type_2",
                "pianox_timbre_2",
                "pianox_touch_2",
                "pianox_neutral_2",
            ],
        ];
        let targets = [&mut engine.piano_a, &mut engine.piano_b];
        for ((p, t), [type_id, timbre_id, touch_id, neutral_id]) in
            self.layers.iter().zip(targets).zip(IDS)
        {
            t.soft_release = p.soft_release.value();
            t.unison = p.unison.value() as u8;
            t.dyn_comp = p.dyn_comp.value() as u8;
            t.octave_shift = p.octave.value() as i8;
            if let Some(c) = category_from_index(p.category.value()).filter(|_| applies(type_id)) {
                t.category = c;
            }
            if let Some(m) = timbre_from_index(p.timbre.value()).filter(|_| applies(timbre_id)) {
                t.timbre = m;
            }
            if p.neutral.value() && applies(neutral_id) {
                t.timbre = PianoTimbre::Off;
            }
            if let Some(k) = touch_from_index(p.touch.value()).filter(|_| applies(touch_id)) {
                t.touch = k;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program_hold::Group;

    #[test]
    fn defaults_leave_the_engine_unchanged() {
        let mut engine = Stage4Engine::new(44100.0);
        PianoLayerBank::default().sync_to_engine(&mut engine, |_| true);
        assert!(!engine.piano_a.soft_release);
        assert_eq!(engine.piano_a.unison, 0);
        assert_eq!(engine.piano_b.dyn_comp, 0);
        assert_eq!(engine.piano_b.octave_shift, 0);
    }

    #[test]
    fn values_reach_the_matching_layer_only() {
        let mut bank = PianoLayerBank::default();
        let range = |min, max| IntRange::Linear { min, max };
        bank.layers[1].unison = IntParam::new("Unison", 2, range(0, 3));
        bank.layers[1].dyn_comp = IntParam::new("Dyn Comp", 3, range(0, 3));
        bank.layers[1].octave = IntParam::new("Octave Shift", -1, range(-2, 2));
        bank.layers[1].soft_release = BoolParam::new("Soft Release", true);
        let mut engine = Stage4Engine::new(44100.0);
        bank.sync_to_engine(&mut engine, |_| true);
        assert_eq!(engine.piano_b.unison, 2);
        assert_eq!(engine.piano_b.dyn_comp, 3);
        assert_eq!(engine.piano_b.octave_shift, -1);
        assert!(engine.piano_b.soft_release);
        assert_eq!(engine.piano_a.unison, 0);
        assert!(!engine.piano_a.soft_release);
    }

    #[test]
    fn type_timbre_and_touch_overrides_reach_one_layer_and_minus_one_follows_global() {
        let mut engine = Stage4Engine::new(44100.0);
        let (cat, tim, tch) = (
            engine.piano_a.category,
            engine.piano_a.timbre,
            engine.piano_a.touch,
        );
        let mut bank = PianoLayerBank::default();
        let range = |min, max| IntRange::Linear { min, max };
        bank.layers[1].category = IntParam::new("c", 3, range(-1, 5));
        bank.layers[1].timbre = IntParam::new("t", 4, range(-1, 4));
        bank.layers[1].touch = IntParam::new("k", 2, range(-1, 2));
        bank.sync_to_engine(&mut engine, |_| true);
        assert_eq!(engine.piano_b.category, PianoCategory::Clav);
        assert_eq!(engine.piano_b.timbre, PianoTimbre::Dyno2);
        assert_eq!(engine.piano_b.touch, VelocityTouch::Heavy);
        assert_eq!(
            (
                engine.piano_a.category,
                engine.piano_a.timbre,
                engine.piano_a.touch
            ),
            (cat, tim, tch),
            "-1 leaves layer A on the global values"
        );
        assert_eq!(category_from_index(-1), None);
        assert_eq!(timbre_from_index(5), None);
        assert_eq!(touch_from_index(-1), None);
    }

    #[test]
    fn neutral_wins_over_the_timbre_override_and_a_left_over_one_is_skipped() {
        let mut bank = PianoLayerBank::default();
        bank.layers[0].timbre = IntParam::new("t", 2, IntRange::Linear { min: -1, max: 4 });
        bank.layers[0].neutral = BoolParam::new("n", true);
        let mut engine = Stage4Engine::new(44100.0);
        bank.sync_to_engine(&mut engine, |_| true);
        assert_eq!(engine.piano_a.timbre, PianoTimbre::Off);
        engine.piano_a.timbre = PianoTimbre::Soft;
        bank.sync_to_engine(&mut engine, |_| false);
        assert_eq!(engine.piano_a.timbre, PianoTimbre::Soft);
    }

    #[test]
    fn an_override_from_before_a_load_stays_out_until_it_is_picked_again() {
        let mut p = crate::params::Stage4Params::default();
        p.piano_layers.layers[0].category =
            IntParam::new("t", 3, IntRange::Linear { min: -1, max: 5 });
        let p = std::sync::Arc::new(p);
        p.program_hold.bind(&p);
        let mut engine = Stage4Engine::new(44100.0);
        engine.piano_a.category = PianoCategory::Upright;
        p.program_hold.hold(Group::PROGRAM);
        // Another per-layer control arms the group.
        p.program_hold.set_test_value("pianox_dyn_comp_1", 1.0);
        p.program_hold.observe();
        p.sync_to_engine(&mut engine);
        assert_eq!(engine.piano_a.category, PianoCategory::Upright);
        // The user picks the very type the host already held.
        p.program_hold
            .arm_written("pianox_type_1", Group::PianoLayers);
        p.sync_to_engine(&mut engine);
        assert_eq!(engine.piano_a.category, PianoCategory::Clav);
    }

    #[test]
    fn ids_follow_the_additive_scheme() {
        let bank = PianoLayerBank::default();
        let ids: Vec<String> = bank.param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids.len(), 16);
        assert!(ids.contains(&"soft_release_1".to_string()));
        assert!(ids.contains(&"octave_2".to_string()));
    }
}
