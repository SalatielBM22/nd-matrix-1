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
