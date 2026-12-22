//! Stage selection against the real ARM program recall (`synth-knob-words-recall.csv`, D490) and
//! the render effect of `SynthLayer::knob_words`.

use super::test_util::render_n;
use super::*;
use crate::cbin::synth_raw::filter_model_of_type;

const RECALL: &str = include_str!("../../../../docs/research/data/synth-knob-words-recall.csv");

struct Row<'a>(Vec<&'a str>);

impl Row<'_> {
    fn num(&self, i: usize) -> u32 {
        self.0[i].parse().unwrap()
    }
    fn stage(&self, i: usize) -> u32 {
        u32::from_str_radix(&self.0[i][2..], 16).unwrap() & 0x00ff_ffff
    }
}

/// `program,layer,filter_on,flt_type,cutoff_knob,res_knob,osc_mode,osc_type,category,wave,morph,
/// cell_knob,stage_word1,stage_word0`
fn rows() -> impl Iterator<Item = Row<'static>> {
    RECALL.lines().skip(1).map(|l| Row(l.split(',').collect()))
}

fn filter_pc(kind: FwFilterType) -> u32 {
    match kind {
        FwFilterType::Lp2 => 0x12_53bd,
        FwFilterType::Lp4 => 0x12_566e,
        FwFilterType::Ladder => 0x12_549d,
        FwFilterType::Stage3 => 0x12_57b2,
        FwFilterType::Bp4 => 0x12_5913,
        FwFilterType::Hp4 => 0x12_5a50,
    }
}

#[test]
fn the_filter_stage_selection_equals_the_firmware_on_every_recalled_layer() {
    let mut types = [0usize; 6];
    for r in rows() {
        let (on, raw) = (r.num(2) == 1, r.num(3));
        let pc = if !on {
            0x12_5b79
        } else if raw == 3 {
            filter_pc(FwFilterType::Stage3) // `--synth-stage3`
        } else {
            types[raw as usize] += 1;
            filter_pc(FwFilterType::from_model_stages(filter_model_of_type(raw)))
        };
        assert_eq!(r.stage(12), pc, "{} layer {}", r.0[0], r.0[1]);
    }
    assert!(
        types.iter().enumerate().all(|(t, n)| t == 3 || *n > 0),
        "{types:?}"
    );
}

/// Stage pc of each modelled ANALOG stage (`data/synth-wave-types.csv`).
fn wave_pc(stage: FwStage) -> u32 {
    use FwStage::*;
    match stage {
        Noise => 0x12_1fd8,
        ShapeSquare => 0x12_1ab5,
        Super => 0x12_1d6d,
        Super1 => 0x12_1e9d,
        Super24 => 0x12_4985,
        Multi => 0x12_1c54,
        Shape3 => 0x12_0f55,
        Shape4 => 0x12_145e,
        ShapeSine => 0x12_3427,
        ShapeSineFold => 0x12_35c9,
        ShapeSineGain => 0x12_32a5,
        ShapeSine3 => 0x12_377d,
        ShapeSineHp => 0x12_0dab,
        ShapeSineRes => 0x12_2f1f,
        Sync1 => 0x12_26dd,
        Sync2 => 0x12_2a32,
        Sync3 => 0x12_2c5c,
        Sync6 => 0x12_39be,
        Sync7 => 0x12_3c7c,
        Sync8 => 0x12_3fe9,
        SubOsc => 0x12_179a,
        MiscPink => 0x12_2030,
        MiscLowpass => 0x12_2151,
        MiscFm => 0x12_2417,
    }
}

#[test]
fn the_oscillator_stage_follows_mode_and_wave_as_the_firmware_does() {
    let (mut modelled, mut samples, mut fm, mut wavetable) = (0, 0, 0, 0);
    for r in rows() {
        let pc = r.stage(13);
        match r.0[6] {
            // SAMPLES: the ARM installs the marker stage, whatever analog wave is stored
            "Sample" => {
                samples += 1;
                assert_eq!(pc, 0x12_4b6d, "{}", r.0[0]);
            }
            "Fm" => {
                fm += 1;
                assert!(pc == 0x12_4269 || pc == 0x12_453f, "{}", r.0[0]);
            }
            "Wavetable" => {
                wavetable += 1;
                assert_eq!(pc, 0x12_47b6, "{}", r.0[0]);
            }
            _ => {
                let (cat, wave) = (r.num(8) as u8, r.num(9) as u8);
                if let Some(stage) = FwStage::from_category_wave(cat, wave) {
                    modelled += 1;
                    assert_eq!(pc, wave_pc(stage), "{} cat {cat} wave {wave}", r.0[0]);
                }
            }
        }
    }
    assert!(modelled > 60 && samples > 0 && fm > 0 && wavetable > 0);
}

fn bright_layer(words: bool) -> Vec<[f32; 2]> {
    let mut s = SynthLayer::new(48_000.0);
    s.chain = SynthChain::FirmwareStrip;
    s.waveform = VaWaveform::Saw;
    s.filter_model = FilterModel::Lp24;
    s.attack_sec = 0.002;
    s.decay_sec = 45.0;
    s.sustain_level = 1.0;
    s.cutoff_hz = 21_000.0; // knob 123, above the 10.9 kHz clip of the idle-ramp round trip
    s.cutoff_knob = Some(123);
    s.knob_words = words;
    s.note_on(81, 100);
    render_n(&mut s, 4_800)
}

#[test]
fn knob_words_opens_the_filter_above_the_old_round_trip_clip() {
    let (old, new) = (bright_layer(false), bright_layer(true));
    let diff: f32 = old
        .iter()
        .zip(&new)
        .map(|(a, b)| (a[0] - b[0]).powi(2))
        .sum();
    assert!(diff > 1e-4, "{diff}");
    assert!(new.iter().all(|f| f[0].is_finite() && f[1].is_finite()));
}
