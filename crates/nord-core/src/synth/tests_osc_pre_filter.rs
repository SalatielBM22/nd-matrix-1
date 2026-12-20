//! `fw_osc_pre_filter` (`--synth-osc-pre-filter`, D340): the oscillator stage constant 0.25 scales
//! the filter input, as in the ORG core 2 chain, not the filter output. A linear filter cannot tell
//! the difference; the saturating Ladder24 loop of the Boxxx kick can (a 12 dB level step).

use super::p_table::PWave;
use super::*;

/// A strip chain Ladder24 layer set up like Boxxx layer A: 35 Hz cutoff, resonance 0.85, filter
/// envelope amount 0.5827 with a 68 ms decay, exact firmware pole, firmware envelope law.
fn boxxx_like(osc_pre_filter: bool) -> SynthLayer {
    boxxx_like_at(osc_pre_filter, 48_000.0)
}

fn boxxx_like_at(osc_pre_filter: bool, fs: f32) -> SynthLayer {
    let mut s = SynthLayer::new(fs);
    s.chain = SynthChain::FirmwareStrip;
    // Boxxx layer A is PURE wave 6, white noise in the stage path, at the P table noise row.
    s.p_table = Some(PTableSpec::BUILTIN.table());
    s.p_wave = PWave::Noise;
    s.strip_stage = Some(FwStage::Noise);
    s.strip_stages = true;
    s.filter_model = FilterModel::Ladder24;
    s.cutoff_hz = 35.0;
    s.resonance = 0.85;
    s.filter_env_amount = 0.5827;
    s.filter_env_dedicated = true;
    s.filter_env_attack_sec = 0.0005;
    s.filter_env_decay_sec = 0.068;
    s.attack_sec = 0.0005;
    s.decay_sec = 0.34;
    s.sustain_level = 0.0;
    s.fw_ladder_law = true;
    s.fw_ladder_rate = true;
    s.fw_env_law = true;
    s.fw_osc_pre_filter = osc_pre_filter;
    s
}

fn render(s: &mut SynthLayer, frames: usize) -> Vec<f32> {
    s.note_on(43, 100);
    (0..frames).map(|_| s.render_frame()[0]).collect()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

#[test]
fn flag_is_off_by_default() {
    assert!(!SynthLayer::new(48_000.0).fw_osc_pre_filter);
}

#[test]
fn a_linear_filter_cannot_tell_where_the_constant_sits() {
    for model in [FilterModel::Lp12, FilterModel::Lp24, FilterModel::BandPass] {
        let mut a = boxxx_like(false);
        let mut b = boxxx_like(true);
        for s in [&mut a, &mut b] {
            // a small sine keeps the stage filter clip out of play: the linear regime
            s.p_table = None;
            s.strip_stages = false;
            s.waveform = VaWaveform::Sine;
            s.filter_model = model;
            s.cutoff_hz = 900.0;
            s.resonance = 0.3;
            s.filter_env_amount = 0.0;
            s.sustain_level = 1.0;
        }
        let (x, y) = (render(&mut a, 6_000), render(&mut b, 6_000));
        let scale = peak(&x).max(1e-6);
        let worst = x
            .iter()
            .zip(&y)
            .fold(0.0f32, |m, (p, q)| m.max((p - q).abs()));
        assert!(worst / scale < 1e-3, "{model:?}: {worst} of {scale}");
    }
}

#[test]
fn the_ladder_ring_keeps_its_saturated_level_ahead_of_the_constant() {
    // Self-oscillation of the bit exact loop settles at 0.12 to 0.2 at the filter output whatever
    // the input level (`tools/synth_filter_ladder.py` model, cutoff swept from 74 semitones);
    // the default scales that by 0.25 after the filter, the flag does not.
    let off = peak(&render(&mut boxxx_like(false), 9_600));
    let on = peak(&render(&mut boxxx_like(true), 9_600));
    assert!(off.is_finite() && on.is_finite() && on < 1.0, "{off} {on}");
    assert!(on > 0.05, "saturated ring {on}");
    assert!(
        on / off > 2.0,
        "off {off}, on {on}: {} dB",
        20.0 * (on / off).log10()
    );
}

#[test]
fn the_constant_has_no_rate_term_so_the_ring_level_holds_at_44_1_48_and_96_khz() {
    // The constant is a plain 0.25: the ring level of the three host rates stays within 3 dB
    // (the ring is saturation limited, the pole comes from the exact rate law).
    let peaks: Vec<f32> = [44_100.0f32, 48_000.0, 96_000.0]
        .iter()
        .map(|&fs| {
            let mut s = boxxx_like_at(true, fs);
            s.note_on(43, 100);
            let frames = (0.2 * fs) as usize;
            (0..frames).fold(0.0f32, |m, _| m.max(s.render_frame()[0].abs()))
        })
        .collect();
    let (lo, hi) = peaks
        .iter()
        .fold((f32::MAX, 0.0f32), |(l, h), &p| (l.min(p), h.max(p)));
    assert!(lo > 0.05, "{peaks:?}");
    assert!(20.0 * (hi / lo).log10() < 3.0, "{peaks:?}");
}
