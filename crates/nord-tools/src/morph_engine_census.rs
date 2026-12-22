//! The morph depths the native engine holds after a program load, named by firmware edit id, so
//! they can be compared with the depths the firmware loads (`tools/arm_morph_census.py`, with
//! `tools/arm_morph_compare.py`).

use nord_core::engine::Stage4Engine;
use nord_core::morph::MorphParameter;

/// Controller names of the census, in the order of the firmware value cells.
pub const SOURCES: [&str; 3] = ["wheel", "at", "pedal"];

/// One depth of the engine: firmware parameter name, instance (layer / chain) and the three
/// depths in the parameter's own steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Depth {
    pub name: &'static str,
    /// Layer level and FX chain: `0..7` (Organ A, B, Piano A, B, Synth A, B, C). Synth slots:
    /// `0..3` (layers A, B, C).
    pub instance: usize,
    pub steps: [f32; 3],
}

/// Steps per unit of each synth slot of `SynthMorphSet` (`0..127` ids; Osc Env Amount is
/// `-60..60`, so the engine's knob position spans 120 steps).
const SYNTH_SLOTS: [(&str, f32); nord_core::synth_morph::SLOTS] = [
    ("Edt_Syn_kOscCtrl", 127.0),
    ("Edt_Syn_kFltRes", 127.0),
    ("Edt_Syn_kLFORateClkDiv", 127.0),
    ("Edt_Syn_kLFOAmt", 127.0),
    ("Edt_Syn_kFltEnvAmt", 127.0),
    ("Edt_Syn_kOscEnvAmt", 120.0),
    ("Edt_Syn_kArpRange", 127.0),
];

const LEVEL_NAMES: [&str; 7] = [
    "Edt_OrgCom_kLayerLevelOrgA",
    "Edt_OrgCom_kLayerLevelOrgB",
    "Edt_PnoCom_kLayerLevelPnoA",
    "Edt_PnoCom_kLayerLevelPnoB",
    "Edt_SynCom_kLayerLevelSynA",
    "Edt_SynCom_kLayerLevelSynB",
    "Edt_SynCom_kLayerLevelSynC",
];

fn steps(p: &MorphParameter, scale: f32) -> Option<[f32; 3]> {
    let s = [p.delta_wheel, p.delta_aftertouch, p.delta_pedal].map(|d| d * scale);
    s.iter().any(|v| v.abs() > 1e-3).then_some(s)
}

/// Every non-zero depth the engine holds.
pub fn engine_depths(e: &Stage4Engine) -> Vec<Depth> {
    let mut out = Vec::new();
    let mut add = |name, instance, p: &MorphParameter, scale| {
        if let Some(steps) = steps(p, scale) {
            out.push(Depth {
                name,
                instance,
                steps,
            });
        }
    };
    for (i, p) in e.layer_levels.iter().enumerate() {
        add(LEVEL_NAMES[i], i, p, 127.0);
    }
    for (i, p) in e.synth_cutoff_morph.iter().enumerate() {
        add("Edt_Syn_kFltFreq", i, p, 127.0);
    }
    for (i, set) in e.synth_morph.iter().enumerate() {
        for (k, (name, scale)) in SYNTH_SLOTS.into_iter().enumerate() {
            add(name, i, set.slot(k), scale);
        }
    }
    for (i, chain) in e.fx_chains.iter().enumerate() {
        let m = &chain.morph;
        for (name, p, scale) in [
            ("Edt_Effects_kFx1RateClkDiv", &m.mod1_rate, 127.0),
            ("Edt_Effects_kFx1Amt", &m.mod1_amount, 127.0),
            ("Edt_Effects_kFx2Rate", &m.mod2_rate, 127.0),
            ("Edt_Effects_kFx2Amt", &m.mod2_amount, 127.0),
            ("Edt_Effects_kAmpMidFreq", &m.eq_mid_freq, 127.0),
            ("Edt_Effects_kAmpDrive", &m.amp_drive, 127.0),
            ("Edt_Effects_kDlyMix", &m.delay_mix, 127.0),
            ("Edt_Effects_kDlyFbkAmt", &m.delay_feedback, 127.0),
            ("Edt_Effects_kRvbAmt", &m.reverb_amount, 127.0),
            ("Edt_Effects_kDlyRateClkDiv", &m.delay_rate, 16_383.0),
        ] {
            add(name, i, p, scale);
        }
    }
    out
}

fn keep(p: &mut MorphParameter, on: bool) {
    if !on {
        p.delta_wheel = 0.0;
        p.delta_aftertouch = 0.0;
        p.delta_pedal = 0.0;
    }
}

/// Clears every depth of the engine except those of `name` on `instance`, so a render with the
/// controller up shows whether that one depth reaches the audio.
pub fn keep_only(e: &mut Stage4Engine, name: &str, instance: usize) {
    for (i, p) in e.layer_levels.iter_mut().enumerate() {
        keep(p, name == LEVEL_NAMES[i] && instance == i);
    }
    for (i, p) in e.synth_cutoff_morph.iter_mut().enumerate() {
        keep(p, name == "Edt_Syn_kFltFreq" && instance == i);
    }
    for (i, set) in e.synth_morph.iter_mut().enumerate() {
        for (k, (slot, _)) in SYNTH_SLOTS.into_iter().enumerate() {
            keep(set.slot_mut(k), name == slot && instance == i);
        }
    }
    for (i, chain) in e.fx_chains.iter_mut().enumerate() {
        let m = &mut chain.morph;
        for (slot, p) in [
            ("Edt_Effects_kFx1RateClkDiv", &mut m.mod1_rate),
            ("Edt_Effects_kFx1Amt", &mut m.mod1_amount),
            ("Edt_Effects_kFx2Rate", &mut m.mod2_rate),
            ("Edt_Effects_kFx2Amt", &mut m.mod2_amount),
            ("Edt_Effects_kAmpMidFreq", &mut m.eq_mid_freq),
            ("Edt_Effects_kAmpDrive", &mut m.amp_drive),
            ("Edt_Effects_kDlyMix", &mut m.delay_mix),
            ("Edt_Effects_kDlyFbkAmt", &mut m.delay_feedback),
            ("Edt_Effects_kRvbAmt", &mut m.reverb_amount),
            ("Edt_Effects_kDlyRateClkDiv", &mut m.delay_rate),
        ] {
            keep(p, name == slot && instance == i);
        }
    }
}

/// Level of `b - a` against `a` in dB; `None` when the two renders are bit identical.
pub fn difference_db(a: &[f32], b: &[f32]) -> Option<f64> {
    if a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits()) {
        return None;
    }
    let power = |it: &mut dyn Iterator<Item = f64>| it.map(|v| v * v).sum::<f64>();
    let d = power(&mut a.iter().zip(b).map(|(x, y)| f64::from(y - x)));
    let r = power(&mut a.iter().map(|x| f64::from(*x)));
    Some(10.0 * (d.max(1e-30) / r.max(1e-30)).log10())
}

/// CSV rows `program,name,instance,wheel,at,pedal` of one program.
pub fn csv_rows(program: &str, depths: &[Depth]) -> String {
    depths
        .iter()
        .map(|d| {
            let [w, a, p] = d.steps.map(|v| v.round() as i32);
            format!("\"{program}\",{},{},{w},{a},{p}\n", d.name, d.instance)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depths_are_named_by_firmware_id_and_scaled_to_steps() {
        let mut e = Stage4Engine::new(48_000.0);
        assert!(engine_depths(&e).is_empty());
        e.layer_levels[6].delta_wheel = 30.0 / 127.0;
        e.synth_cutoff_morph[0].delta_aftertouch = -10.0 / 127.0;
        e.synth_morph[1].osc_env_amount.delta_pedal = 12.0 / 120.0;
        e.fx_chains[3].morph.delay_rate.delta_wheel = -8319.0 / 16_383.0;
        let d = engine_depths(&e);
        let rows = csv_rows("p", &d);
        assert_eq!(
            rows,
            "\"p\",Edt_SynCom_kLayerLevelSynC,6,30,0,0\n\
             \"p\",Edt_Syn_kFltFreq,0,0,-10,0\n\
             \"p\",Edt_Syn_kOscEnvAmt,1,0,0,12\n\
             \"p\",Edt_Effects_kDlyRateClkDiv,3,-8319,0,0\n"
        );
    }

    #[test]
    fn keep_only_leaves_the_one_depth() {
        let mut e = Stage4Engine::new(48_000.0);
        e.layer_levels[1].delta_wheel = 0.5;
        e.synth_cutoff_morph[1].delta_wheel = 0.5;
        e.synth_morph[2].resonance.delta_wheel = 0.5;
        e.fx_chains[4].morph.mod1_rate.delta_wheel = 0.5;
        e.fx_chains[5].morph.mod1_rate.delta_wheel = 0.5;
        keep_only(&mut e, "Edt_Effects_kFx1RateClkDiv", 4);
        let d = engine_depths(&e);
        assert_eq!(d.len(), 1);
        assert_eq!(
            (d[0].name, d[0].instance),
            ("Edt_Effects_kFx1RateClkDiv", 4)
        );
    }

    #[test]
    fn difference_is_none_only_for_identical_renders() {
        assert_eq!(difference_db(&[0.5, -0.5], &[0.5, -0.5]), None);
        let d = difference_db(&[1.0, 0.0], &[1.1, 0.0]).unwrap();
        assert!((d + 20.0).abs() < 1e-3, "{d}");
    }

    #[test]
    fn every_synth_slot_has_a_name() {
        assert_eq!(SYNTH_SLOTS.len(), nord_core::synth_morph::SLOTS);
    }
}
