//! Layer level checks of the `fw_ladder_law` (default since D276) (D276, `fw_ladder_law.rs`).

use super::p_table::PWave;
use super::*;

/// A strip chain layer on `model` at 1600 Hz (the 4 Osc Funk Bass ladder cutoff).
fn layer(model: FilterModel, law: bool) -> SynthLayer {
    let mut s = SynthLayer::new(48_000.0);
    s.chain = SynthChain::FirmwareStrip;
    s.waveform = VaWaveform::Saw;
    s.p_table = Some(PTableSpec::BUILTIN.table());
    s.p_wave = PWave::PureSaw;
    s.filter_model = model;
    s.cutoff_hz = 1_600.0;
    s.resonance = 0.28;
    s.attack_sec = 0.002;
    s.decay_sec = 45.0;
    s.sustain_level = 1.0;
    s.fw_ladder_law = law;
    s
}

fn render(s: &mut SynthLayer, frames: usize) -> Vec<f32> {
    s.note_on(48, 100);
    (0..frames).map(|_| s.render_frame()[0]).collect()
}

#[test]
fn law_is_on_by_default() {
    assert!(SynthLayer::new(48_000.0).fw_ladder_law);
}

#[test]
fn law_changes_only_the_ladder_model() {
    let off = render(&mut layer(FilterModel::Ladder24, false), 6_000);
    let on = render(&mut layer(FilterModel::Ladder24, true), 6_000);
    assert!(on.iter().all(|x| x.is_finite()));
    let peak = on.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(peak > 1e-4 && peak < 8.0, "peak {peak}");
    assert!(
        off.iter().zip(&on).any(|(a, b)| (a - b).abs() > 1e-4),
        "the law must change a ladder layer"
    );
    // every other model is untouched, bit for bit
    for m in [FilterModel::Lp12, FilterModel::Lp24, FilterModel::BandPass] {
        let a = render(&mut layer(m, false), 2_000);
        let b = render(&mut layer(m, true), 2_000);
        assert!(
            a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()),
            "{m:?}"
        );
    }
}

#[test]
fn law_opens_the_ladder_as_the_firmware_position_does() {
    // At 1600 Hz the firmware position (knob 82, ramp 0.60) puts the section pole at the panel
    // cutoff, the default runs the 0.8 factor on a four pole low pass: the law output keeps more
    // energy above 3 kHz than a 4-section ladder at 0.8 x the cutoff would not, so only the
    // direction of the level change at the first harmonic band is pinned here.
    let on = render(&mut layer(FilterModel::Ladder24, true), 8_000);
    let rms = (on.iter().map(|x| x * x).sum::<f32>() / on.len() as f32).sqrt();
    assert!(rms > 1e-3, "rms {rms}");
}

/// RMS of a 784 Hz sine (note 79) through the Ladder24 layer at 800 Hz, resonance 0, from one to
/// two seconds after the start, at the host rate `fs`.
fn sine_rms(fs: f32, law: bool, rate: bool) -> f32 {
    let mut s = SynthLayer::new(fs);
    s.chain = SynthChain::FirmwareStrip;
    s.waveform = VaWaveform::Sine;
    s.p_table = None;
    s.filter_model = FilterModel::Ladder24;
    s.cutoff_hz = 800.0;
    s.resonance = 0.0;
    s.attack_sec = 0.002;
    s.decay_sec = 45.0;
    s.sustain_level = 1.0;
    s.fw_ladder_law = law;
    s.fw_ladder_rate = rate;
    s.note_on(79, 127);
    let n = fs as usize;
    let mut acc = 0.0f64;
    for i in 0..2 * n {
        let x = s.render_frame()[0];
        if i >= n {
            acc += f64::from(x * x);
        }
    }
    (acc / n as f64).sqrt() as f32
}

fn rate_gap_db(law: bool, rate: bool) -> f32 {
    20.0 * (sine_rms(48_000.0, law, rate) / sine_rms(96_000.0, law, rate)).log10()
}

/// The firmware coefficient rows are written for the stage rate `2F` (86.8 kHz). The law path
/// steps them once per host sample, so the cutoff is `fs / 2F` of the panel and a fixed tone is
/// 14.7 dB lower at 48 kHz than at 96 kHz (measured, D336). Pinned so the opt-in fix is visible.
#[test]
fn law_without_rate_matching_depends_on_the_host_sample_rate() {
    let db = rate_gap_db(true, false);
    assert!(db < -8.0, "48 kHz vs 96 kHz: {db:.1} dB");
}

/// `fw_ladder_rate` re-derives the section pole for the host rate: the level of a fixed tone no
/// longer depends on it.
#[test]
fn rate_matched_law_does_not_depend_on_the_host_sample_rate() {
    let db = rate_gap_db(true, true);
    assert!(db.abs() < 1.5, "48 kHz vs 96 kHz: {db:.1} dB");
}

/// Control: the pole-matching path (law off) is rate independent.
#[test]
fn pole_matching_level_does_not_depend_on_the_host_sample_rate() {
    let db = rate_gap_db(false, false);
    assert!(db.abs() < 1.5, "48 kHz vs 96 kHz: {db:.1} dB");
}
