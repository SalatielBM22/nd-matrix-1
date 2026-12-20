//! Sample preset of a Synth layer (manual p.29, p.38).
//!
//! A sample loaded from the Sample Library arrives with its own settings: preset Amp envelope and
//! velocity, filter Off, LFO off and a preset vibrato rate. Holding Waveform while turning the
//! SAMPLE dial is KEEP EDITS and skips them. [`SynthLayer::load_sample`] is KEEP EDITS (audio swap
//! only, what a program load needs); [`SynthLayer::load_sample_preset`] is the normal load.
//!
//! The per-sample preset words live in the `.nsmp4` and are not decoded, so every value below is a
//! single layer-wide `ASSUMED` stand-in for the behaviour the manual describes. The panel writes the
//! same constants through `SynthParam` edits (`nord-gui` `ui_state/synth/sample_preset.rs`).

use super::{SynthLayer, SynthSampleSound};
use std::sync::Arc;

// The manual (p.28-29, p.37) says Amp Env and Velocity are "set to values defined in the Sample
// itself", so the single layer-wide Amp values below are not the instrument's behaviour: each
// sample carries its own. They stay ASSUMED until the per-sample words are decoded.

/// ASSUMED: preset Amp attack 2 ms (an instant but click-free start for recorded attacks). Confirm
/// by reading the amp envelope words a normal sample load writes on the ARM side.
pub const PRESET_AMP_ATTACK_SEC: f32 = 0.002;
/// ASSUMED: preset Amp decay is Hold (`decay_sec >= 44`, see `synth_params::HOLD_DECAY_MS`), so the
/// recording sounds for as long as the key is held instead of fading with the 0.3 s default.
pub const PRESET_AMP_DECAY_SEC: f32 = 45.0;
/// ASSUMED: preset Amp release 0.3 s, a natural tail without a click on key-up.
pub const PRESET_AMP_RELEASE_SEC: f32 = 0.3;
/// ASSUMED: preset Amp velocity at full sensitivity (`amp_velocity` 1.0, setting 3); the multisample
/// velocity layers already carry the dynamics, so the amp follows velocity as well.
pub const PRESET_AMP_VELOCITY: f32 = 1.0;
/// ASSUMED: the panel has no Off state for the filter, so the GUI path writes the open end of the
/// cutoff knob, 15 kHz (`FREQ_MAX` of the panel pot). The manual (p.29) says the filter is turned
/// Off: [`SynthLayer::apply_sample_preset`] therefore also clears `filter_on`, the engine bypass.
pub const PRESET_CUTOFF_HZ: f32 = 15_000.0;
/// ASSUMED: preset vibrato rate 5.5 Hz. The manual (p.37) gives it only as the menu default, not
/// as a sample preset; the per-sample value is not decoded.
pub const PRESET_VIBRATO_RATE_HZ: f32 = 5.5;

impl SynthLayer {
    /// Writes the sample preset (manual p.29): preset Amp envelope and velocity, filter Off (cutoff
    /// wide open, no resonance, drive, key tracking or envelope), LFO off, preset vibrato rate.
    ///
    /// The oscillator, voice, pitch and arpeggiator settings are untouched.
    pub fn apply_sample_preset(&mut self) {
        // A program's stored strip knobs override the seconds below (`strip_path.rs`).
        self.strip_knobs = None;
        self.attack_sec = PRESET_AMP_ATTACK_SEC;
        self.decay_sec = PRESET_AMP_DECAY_SEC;
        self.release_sec = PRESET_AMP_RELEASE_SEC;
        self.amp_velocity = PRESET_AMP_VELOCITY;
        self.filter_on = false;
        self.cutoff_hz = PRESET_CUTOFF_HZ.min(0.49 * self.sample_rate);
        self.resonance = 0.0;
        self.filter_drive = 0.0;
        self.filter_env_amount = 0.0;
        self.filter_env_vel_amount = 0.0;
        self.kb_track = 0;
        self.lfo_amount = 0.0;
        self.vibrato_rate_hz = PRESET_VIBRATO_RATE_HZ;
    }

    /// Normal sample load: swaps the audio like [`Self::load_sample`] and applies the sample preset.
    /// Returns nothing to free; call outside the audio thread.
    pub fn load_sample_preset(&mut self, sound: Option<Arc<SynthSampleSound>>) {
        self.load_sample(sound);
        self.apply_sample_preset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edited() -> SynthLayer {
        let mut s = SynthLayer::new(48_000.0);
        s.attack_sec = 2.0;
        s.decay_sec = 0.1;
        s.release_sec = 9.0;
        s.amp_velocity = 0.0;
        s.cutoff_hz = 300.0;
        s.resonance = 0.9;
        s.filter_drive = 0.8;
        s.filter_env_amount = 0.7;
        s.kb_track = 3;
        s.lfo_amount = 0.6;
        s.vibrato_rate_hz = 7.0;
        s
    }

    #[test]
    fn the_preset_drops_the_strip_knobs_of_a_loaded_program() {
        let mut s = edited();
        let k = crate::synth::EnvKnobs {
            attack: 40,
            decay: 90,
            release: 70,
        };
        s.strip_knobs = Some(crate::synth::StripKnobs { amp: k, filter: k });
        s.apply_sample_preset();
        assert!(s.strip_knobs.is_none(), "the preset envelope must be used");
    }

    #[test]
    fn the_preset_opens_the_filter_silences_the_lfo_and_sets_the_amp() {
        let mut s = edited();
        s.apply_sample_preset();
        assert_eq!(s.attack_sec, PRESET_AMP_ATTACK_SEC);
        assert!(s.decay_sec >= 44.0, "Hold");
        assert_eq!(s.release_sec, PRESET_AMP_RELEASE_SEC);
        assert_eq!(s.amp_velocity, PRESET_AMP_VELOCITY);
        assert_eq!(s.cutoff_hz, PRESET_CUTOFF_HZ);
        assert!(!s.filter_on, "filter Off (manual p.29)");
        assert_eq!(
            (s.resonance, s.filter_drive, s.filter_env_amount),
            (0.0, 0.0, 0.0)
        );
        assert_eq!(s.kb_track, 0);
        assert_eq!(s.lfo_amount, 0.0);
        assert_eq!(s.vibrato_rate_hz, PRESET_VIBRATO_RATE_HZ);
    }

    #[test]
    fn keep_edits_load_leaves_every_edit_alone() {
        let mut s = edited();
        let before = (s.attack_sec, s.cutoff_hz, s.lfo_amount, s.vibrato_rate_hz);
        s.load_sample(Some(Arc::new(SynthSampleSound::new_synthetic(
            "A", 60, &[0.0; 64], 48_000.0, None, 0,
        ))));
        assert_eq!(
            before,
            (s.attack_sec, s.cutoff_hz, s.lfo_amount, s.vibrato_rate_hz)
        );
        assert_eq!(s.loaded_sample_name(), Some("A"));
    }

    #[test]
    fn normal_load_swaps_the_audio_and_applies_the_preset() {
        let mut s = edited();
        s.load_sample_preset(Some(Arc::new(SynthSampleSound::new_synthetic(
            "B", 60, &[0.0; 64], 48_000.0, None, 0,
        ))));
        assert_eq!(s.loaded_sample_name(), Some("B"));
        assert_eq!(s.lfo_amount, 0.0);
        assert_eq!(s.attack_sec, PRESET_AMP_ATTACK_SEC);
    }
}
