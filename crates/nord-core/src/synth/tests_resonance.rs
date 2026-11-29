//! Resonance at the top of the knob (full knob = 1.0 since G06) stays finite per filter type.

use super::test_util::*;
use super::*;

#[test]
fn full_resonance_renders_finite_on_every_filter_type() {
    for model in [
        FilterModel::Lp12,
        FilterModel::Lp24,
        FilterModel::Ladder24,
        FilterModel::BandPass,
        FilterModel::HighPass,
    ] {
        let mut s = SynthLayer::new(48_000.0);
        s.filter_model = model;
        s.filter_on = true;
        s.cutoff_hz = 800.0;
        s.resonance = 1.0;
        s.note_on(48, 127);
        let frames = render_n(&mut s, 24_000);
        assert!(
            frames.iter().all(|f| f[0].is_finite() && f[1].is_finite()),
            "{model:?} produced a non finite sample"
        );
        let peak = frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()));
        assert!(peak < 8.0, "{model:?} peak {peak} runs away");
    }
}
