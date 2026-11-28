//! The facts one sounding Synth layer contributes to the usage histogram (`synth_usage`).
//!
//! A fact is a `(parameter, value)` pair of short strings; continuous fields are put into the
//! named buckets below so that a histogram over 384 programs stays readable. Offline tooling:
//! allocates freely. Spec: `docs/research/synth-fast-engine-audit.md` section 3.

use super::facts_layer::{fx_facts, layer_mix_facts, voice_facts};
use nord_core::cbin::{FxDecoded, MorphDeltas, SynthLayerDecoded};
use nord_core::synth::SynthOscMode;

/// ANALOG categories in the `0x2F +15` field order (VERIFIED: ARM list builder `0xC01ADBC0`,
/// `docs/research/synth-wave-categories.md`).
pub const ANALOG_CATEGORIES: [&str; 8] = [
    "PURE",
    "SUB OSC",
    "SYNC",
    "SHAPE",
    "SHAPE SINE",
    "MULTI",
    "SUPER",
    "MISC",
];

/// WAVE categories in the `0x2F +15` field order (same source as [`ANALOG_CATEGORIES`]).
pub const WAVE_CATEGORIES: [&str; 5] = ["BELLS/TINES", "ACOUSTIC", "DIGITAL", "ORGAN", "KEYS"];

/// One `(parameter, value)` observation.
pub type Fact = (String, String);

/// Name of category `i` in `names`, or `?<i>` when the file holds an index the panel lacks.
pub fn category_name(names: &[&str], i: u8) -> String {
    names
        .get(usize::from(i))
        .map_or_else(|| format!("?{i}"), |s| (*s).to_owned())
}

/// Bucket label of `v` against ascending `edges`: `<e0`, `e0..e1`, ..., `>=eN`.
/// ASSUMED: bucket edges are reading aids chosen by ear for this audit, not firmware values.
pub fn bucket(v: f32, edges: &[f32]) -> String {
    let fmt = |e: f32| {
        if e.fract() == 0.0 {
            format!("{e:.0}")
        } else {
            format!("{e}")
        }
    };
    match edges.iter().position(|&e| v < e) {
        Some(0) => format!("<{}", fmt(edges[0])),
        Some(i) => format!("{}..{}", fmt(edges[i - 1]), fmt(edges[i])),
        None => format!(">={}", fmt(edges[edges.len() - 1])),
    }
}

/// Controllers (`wheel`, `at`, `pedal`) with a non-zero morph depth, `none` when there is none.
pub fn morph_label(m: MorphDeltas) -> String {
    let mut parts = Vec::new();
    for (name, d) in [
        ("wheel", m.wheel),
        ("at", m.aftertouch),
        ("pedal", m.ctrl_pedal),
    ] {
        if d.abs() >= 1e-4 {
            parts.push(name);
        }
    }
    if parts.is_empty() {
        "none".to_owned()
    } else {
        parts.join("+")
    }
}

pub(super) fn yes(b: bool) -> String {
    (if b { "on" } else { "off" }).to_owned()
}

pub(super) fn push(out: &mut Vec<Fact>, key: &str, value: impl Into<String>) {
    out.push((key.to_owned(), value.into()));
}

fn osc_facts(l: &SynthLayerDecoded, out: &mut Vec<Fact>) {
    push(out, "osc.mode", format!("{:?}", l.osc_mode));
    match l.osc_mode {
        SynthOscMode::Analog => {
            let cat = category_name(&ANALOG_CATEGORIES, l.osc_category);
            push(out, "osc.analog.wave", format!("{cat}:{}", l.osc_wave));
            push(out, "osc.analog.category", cat);
        }
        SynthOscMode::Wavetable => {
            let cat = category_name(&WAVE_CATEGORIES, l.osc_category);
            push(out, "osc.wave.id", format!("{cat}:{}", l.osc_wave));
            push(out, "osc.wave.category", cat);
        }
        SynthOscMode::Fm => {
            let kind = if l.osc_type == 2 { "FM-I" } else { "FM-H" };
            let group = char::from(b'A' + l.osc_category.min(7));
            push(out, "osc.fm.type", kind);
            push(out, "osc.fm.id", format!("{kind} {group}:{}", l.osc_wave));
        }
        SynthOscMode::Sample => push(out, "osc.sample.id_nonzero", yes(l.sample_id != 0)),
    }
    push(out, "osc.ctrl", bucket(l.detune, &[0.05, 2.5, 5.0, 7.5]));
    push(out, "osc.ctrl.morph", morph_label(l.osc_ctrl_morph));
    push(
        out,
        "pitch.fine_cents",
        nonzero(i32::from(l.pitch_fine_cents)),
    );
    push(
        out,
        "pitch.coarse_semi",
        nonzero(i32::from(l.pitch_coarse_semi)),
    );
    push(out, "octave", l.octave.to_string());
}

fn nonzero(v: i32) -> String {
    if v == 0 {
        "0".to_owned()
    } else {
        format!("{v:+}")
    }
}

fn filter_facts(l: &SynthLayerDecoded, out: &mut Vec<Fact>) {
    push(out, "filter.on", yes(l.filter_on));
    let raw = l.raw.map_or(u8::MAX, |r| r.filter_type);
    push(out, "filter.type_raw", raw.to_string());
    push(out, "filter.type_decoded", format!("{:?}", l.filter_model));
    push(
        out,
        "filter.cutoff_hz",
        bucket(l.filter_cutoff_hz, &[200.0, 800.0, 3000.0, 10000.0]),
    );
    push(
        out,
        "filter.cutoff.morph",
        morph_label(l.filter_cutoff_morph),
    );
    push(
        out,
        "filter.resonance",
        bucket(l.filter_resonance, &[0.05, 0.25, 0.5, 0.75]),
    );
    push(
        out,
        "filter.resonance.morph",
        morph_label(l.filter_resonance_morph),
    );
    push(out, "filter.drive", format!("{:.2}", l.filter_drive));
    push(out, "filter.kb_track", l.kb_track.to_string());
    push(
        out,
        "filter.env_amount",
        bucket(l.filter_env_amount, &[0.05, 0.25, 0.5, 0.75]),
    );
    push(
        out,
        "filter.env_amount.morph",
        morph_label(l.filter_env_amount_morph),
    );
    push(out, "filter.env_dedicated", yes(l.filter_env_dedicated));
    push(out, "filter.env_velocity", yes(l.filter_velocity));
}

/// Time bucket in ms; `hold` for the table end (`ENV_DECAY_MS_TABLE[127]`, panel Hold).
fn env_ms(ms: f32) -> String {
    if !ms.is_finite() || ms >= 44_000.0 {
        "hold".to_owned()
    } else {
        bucket(ms, &[5.0, 50.0, 500.0, 5000.0])
    }
}

fn envelope_facts(l: &SynthLayerDecoded, out: &mut Vec<Fact>) {
    push(out, "amp.attack_ms", env_ms(l.env_attack_ms));
    push(out, "amp.decay_ms", env_ms(l.env_decay_ms));
    push(out, "amp.release_ms", env_ms(l.env_release_ms));
    push(out, "amp.velocity", l.amp_velocity.to_string());
    let amt = l.osc_env_amount;
    let amt_bucket = if amt.abs() < 0.005 {
        "0".to_owned()
    } else {
        format!(
            "{}{}",
            if amt < 0.0 { "-" } else { "+" },
            bucket(amt.abs(), &[0.34, 0.67])
        )
    };
    push(out, "oscenv.amount", amt_bucket);
    push(
        out,
        "oscenv.amount.morph",
        morph_label(l.osc_env_amount_morph),
    );
    if amt.abs() >= 0.005 {
        push(
            out,
            "oscenv.target",
            if l.osc_env_to_pitch {
                "pitch"
            } else {
                "osc_ctrl"
            },
        );
        push(out, "oscenv.velocity", yes(l.osc_env_velocity));
        push(out, "oscenv.decay_ms", env_ms(l.osc_env_decay_ms));
    }
}

fn modulation_facts(l: &SynthLayerDecoded, out: &mut Vec<Fact>) {
    let dest = format!("{:?}", l.lfo_dest);
    let active = dest != "Off";
    push(out, "lfo.dest", dest);
    if active {
        push(out, "lfo.shape", format!("{:?}", l.lfo_shape));
        push(
            out,
            "lfo.rate_hz",
            bucket(l.lfo_rate_hz, &[0.5, 2.0, 8.0, 30.0]),
        );
        push(out, "lfo.amount", bucket(l.lfo_amount, &[0.05, 0.34, 0.67]));
        push(out, "lfo.mst_clk", yes(l.lfo_mst_clk));
    }
    push(out, "lfo.amount.morph", morph_label(l.lfo_amount_morph));
    push(out, "lfo.rate.morph", morph_label(l.lfo_rate_morph));
    let names = ["none", "ON", "DLY", "WHL", "A.T.", "PED"];
    let mode = names
        .get(usize::from(l.vibrato_mode))
        .copied()
        .unwrap_or("?");
    push(out, "vibrato.mode", mode);
    if l.vibrato_mode != 0 {
        push(
            out,
            "vibrato.amount",
            bucket(l.vibrato_amount, &[1.0, 3.0, 6.0]),
        );
    }
}

/// Every fact of one sounding layer with its effect chain, in a fixed order.
pub fn layer_facts(l: &SynthLayerDecoded, fx: &FxDecoded) -> Vec<Fact> {
    let mut out = Vec::new();
    osc_facts(l, &mut out);
    filter_facts(l, &mut out);
    envelope_facts(l, &mut out);
    modulation_facts(l, &mut out);
    voice_facts(l, &mut out);
    layer_mix_facts(l, &mut out);
    fx_facts(fx, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(facts: &'a [Fact], key: &str) -> Option<&'a str> {
        facts
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn buckets_name_their_interval_and_the_open_ends() {
        assert_eq!(bucket(0.0, &[1.0, 5.0]), "<1");
        assert_eq!(bucket(1.0, &[1.0, 5.0]), "1..5");
        assert_eq!(bucket(4.9, &[1.0, 5.0]), "1..5");
        assert_eq!(bucket(5.0, &[1.0, 5.0]), ">=5");
        assert_eq!(bucket(0.3, &[0.25, 0.5]), "0.25..0.5");
    }

    #[test]
    fn morph_labels_list_the_active_controllers() {
        assert_eq!(morph_label(MorphDeltas::default()), "none");
        let m = MorphDeltas {
            wheel: 0.5,
            aftertouch: 0.0,
            ctrl_pedal: -0.2,
        };
        assert_eq!(morph_label(m), "wheel+pedal");
    }

    #[test]
    fn category_names_cover_the_panel_lists_and_flag_unknown_indices() {
        assert_eq!(category_name(&ANALOG_CATEGORIES, 6), "SUPER");
        assert_eq!(category_name(&WAVE_CATEGORIES, 4), "KEYS");
        assert_eq!(category_name(&WAVE_CATEGORIES, 7), "?7");
    }

    #[test]
    fn a_default_layer_reports_its_oscillator_filter_and_voice_facts() {
        let mut l = SynthLayerDecoded {
            osc_mode: SynthOscMode::Analog,
            osc_category: 6,
            osc_wave: 1,
            unison: 2,
            ..SynthLayerDecoded::default()
        };
        l.env_decay_ms = 44_000.0;
        let f = layer_facts(&l, &FxDecoded::default());
        assert_eq!(value(&f, "osc.mode"), Some("Analog"));
        assert_eq!(value(&f, "osc.analog.wave"), Some("SUPER:1"));
        assert_eq!(value(&f, "unison"), Some("2"));
        assert_eq!(value(&f, "amp.decay_ms"), Some("hold"));
        assert_eq!(value(&f, "arp.run"), Some("off"));
        assert!(
            value(&f, "arp.mode").is_none(),
            "arp facts only while it runs"
        );
        assert_eq!(value(&f, "layer.pan"), Some("centre"));
        let hard_left = SynthLayerDecoded {
            pan: 0.0,
            ..SynthLayerDecoded::default()
        };
        let f = layer_facts(&hard_left, &FxDecoded::default());
        assert_eq!(value(&f, "layer.pan"), Some("<0.01"));
    }

    #[test]
    fn resonance_buckets_use_the_unscaled_knob() {
        // G06: the decode no longer carries the 0.95 cap, so the bucket reads the field as is
        // (0.74 used to be divided by 0.95 and land in the top bucket).
        let layer = |r: f32| SynthLayerDecoded {
            filter_resonance: r,
            ..SynthLayerDecoded::default()
        };
        let f = layer_facts(&layer(0.74), &FxDecoded::default());
        assert_eq!(value(&f, "filter.resonance"), Some("0.5..0.75"));
        let f = layer_facts(&layer(1.0), &FxDecoded::default());
        assert_eq!(value(&f, "filter.resonance"), Some(">=0.75"));
    }

    #[test]
    fn fm_and_wave_layers_carry_their_own_identity_keys() {
        let fm = SynthLayerDecoded {
            osc_mode: SynthOscMode::Fm,
            osc_type: 2,
            osc_category: 1,
            osc_wave: 7,
            ..SynthLayerDecoded::default()
        };
        let f = layer_facts(&fm, &FxDecoded::default());
        assert_eq!(value(&f, "osc.fm.id"), Some("FM-I B:7"));
        assert!(value(&f, "osc.analog.wave").is_none());
        let wt = SynthLayerDecoded {
            osc_mode: SynthOscMode::Wavetable,
            osc_category: 2,
            osc_wave: 3,
            ..SynthLayerDecoded::default()
        };
        let f = layer_facts(&wt, &FxDecoded::default());
        assert_eq!(value(&f, "osc.wave.id"), Some("DIGITAL:3"));
    }

    #[test]
    fn an_active_lfo_and_a_morph_show_up_and_an_inactive_lfo_hides_its_details() {
        let off = SynthLayerDecoded {
            lfo_dest: nord_core::synth::LfoDestination::Off,
            ..SynthLayerDecoded::default()
        };
        let f = layer_facts(&off, &FxDecoded::default());
        assert!(value(&f, "lfo.shape").is_none());
        let on = SynthLayerDecoded {
            lfo_dest: nord_core::synth::LfoDestination::OscPitch,
            lfo_rate_hz: 5.0,
            filter_cutoff_morph: MorphDeltas {
                wheel: 0.4,
                ..MorphDeltas::default()
            },
            ..SynthLayerDecoded::default()
        };
        let f = layer_facts(&on, &FxDecoded::default());
        assert_eq!(value(&f, "lfo.dest"), Some("OscPitch"));
        assert_eq!(value(&f, "lfo.rate_hz"), Some("2..8"));
        assert_eq!(value(&f, "filter.cutoff.morph"), Some("wheel"));
    }
}
