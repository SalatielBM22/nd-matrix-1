//! FM Unison (`SynthLayer::fm_unison`, OQ80, opt-in): detuned, panned copies of the FM voice.
//!
//! VERIFIED (run, `docs/research/synth-fm-unison.md`): on an FM program the ARM writes the ratio
//! pairs of `synth_tables::UNISON_VOICES` bit for bit, the pan weights 0.92388 / 0.38268, and a
//! level word of 0.25 (2 voices) or 0.25 / sqrt(2) (4 voices) against 0.25 for one voice.
//! ASSUMED: the copies are copies of the two-operator placeholder, not of the firmware FM stage,
//! and they reuse the analog side assignment and start phases.

use super::dsp::unison_pan;
use super::SynthVoice;
use crate::phase_wrap::wrap_pos;
use crate::synth_tables::{UnisonVoice, UNISON_WEAK_CHANNEL_GAIN};

/// Modulator state of the partner voices; their carrier phase is `SynthVoice::uni_phase`.
#[derive(Debug, Clone, Copy, Default)]
pub struct FmUnisonState {
    mod_phase: [f32; 4],
    op3_phase: [f32; 4],
    feedback: [f32; 4],
}

/// Depth controls of the placeholder FM voice, the same for every partner.
#[derive(Debug, Clone, Copy)]
pub(super) struct FmDepths {
    pub feedback: f32,
    pub sub: f32,
    pub env: f32,
    pub amount: f32,
}

/// Phase steps of the unison-free voice: carrier, modulator and sub modulator ratios.
#[derive(Debug, Clone, Copy)]
pub(super) struct FmSteps {
    pub dt: f32,
    pub ratio: f32,
    pub sub_ratio: f32,
}

/// Per-voice level against one voice (the captured level words, see the module doc).
fn voice_gain(count: usize) -> f32 {
    if count > 2 {
        std::f32::consts::FRAC_1_SQRT_2
    } else {
        1.0
    }
}

/// One stereo sample of the `voices` partners; advances their phases.
pub(super) fn render(
    v: &mut SynthVoice,
    voices: &[UnisonVoice],
    depths: FmDepths,
    steps: FmSteps,
) -> (f32, f32) {
    use std::f32::consts::TAU;
    let weak = UNISON_WEAK_CHANNEL_GAIN;
    let norm = voice_gain(voices.len()) / (1.0 + weak * weak).sqrt();
    let dyn_env = (1.0 - depths.env) + depths.env * v.mod_env;
    let mut acc = (0.0f32, 0.0f32);
    for (k, voice) in voices.iter().enumerate().take(4) {
        let s = &mut v.fm_uni;
        let op3 = (TAU * s.op3_phase[k]).sin();
        let fb = depths.feedback * 1.8 * s.feedback[k];
        let m = (TAU * s.mod_phase[k] + fb + depths.sub * 3.5 * op3).sin();
        s.feedback[k] = 0.5 * (s.feedback[k] + m);
        let t = v.uni_phase[k];
        let y = (TAU * t + 4.0 * depths.amount * dyn_env * m).sin();
        let dt = (steps.dt * voice.ratio).clamp(1e-5, 0.49);
        v.uni_phase[k] = wrap_pos(t + dt, 1.0);
        s.mod_phase[k] = wrap_pos(s.mod_phase[k] + steps.ratio * dt, 1.0);
        s.op3_phase[k] = wrap_pos(s.op3_phase[k] + steps.sub_ratio * dt, 1.0);
        let (gl, gr) = unison_pan(voice.strong_left, weak, norm);
        acc.0 += y * gl;
        acc.1 += y * gr;
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::super::{SynthLayer, SynthOscMode};

    fn render(unison: u8, fm_unison: bool) -> Vec<[f32; 2]> {
        let mut s = SynthLayer::new(48_000.0);
        s.osc_mode = SynthOscMode::Fm;
        s.filter_on = false;
        s.fm_amount = 0.4;
        s.unison = unison;
        s.fm_unison = fm_unison;
        s.note_on(60, 100);
        (0..48_000).map(|_| s.render_frame()).collect()
    }

    #[test]
    fn fm_unison_is_opt_in_and_stereo() {
        assert!(!SynthLayer::new(48_000.0).fm_unison);
        // Off: FM ignores Unison, as before.
        assert_eq!(render(3, false), render(0, false));
        let on = render(3, true);
        assert!(on.iter().any(|f| (f[0] - f[1]).abs() > 1e-3));
        assert!(on.iter().all(|f| f[0].is_finite() && f[1].is_finite()));
        // Unison off renders the same with the flag on.
        assert_eq!(render(0, true), render(0, false));
    }

    #[test]
    fn four_voices_are_scaled_by_one_over_root_two() {
        assert_eq!(super::voice_gain(2), 1.0);
        assert!((super::voice_gain(4) - 0.5f32.sqrt()).abs() < 1e-7);
    }
}
