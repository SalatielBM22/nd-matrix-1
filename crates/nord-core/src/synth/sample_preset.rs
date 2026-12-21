//! Sample preset of a Synth layer (manual p.29, p.38).
//!
//! A sample loaded from the Sample Library arrives with its own settings: Amp envelope and
//! velocity from the sample, filter Off, LFO off and a vibrato rate. Holding Waveform while turning
//! the SAMPLE dial is KEEP EDITS and skips them. [`SynthLayer::load_sample`] is KEEP EDITS (audio
//! swap only, what a program load needs); [`SynthLayer::load_sample_preset`] is the normal load.
//!
//! The per-sample words are the `\0sty` chunk of the `.nsmp4` ([`SampleStyle`], EMPIRICAL against
//! 213 factory layers). A sound without a chunk (synthetic fixtures) falls back to the single
//! layer-wide `ASSUMED` constants below. The panel writes the resolved [`SamplePreset`] through
//! `SynthParam` edits (`nord-gui` `ui_state/synth/sample_preset.rs`).

use super::{SynthLayer, SynthSampleSound};
use crate::cbin::SampleStyle;
use std::sync::Arc;

/// ASSUMED: fallback Amp attack 2 ms for a sound without a `\0sty` chunk (an instant but
/// click-free start). Decoded samples use the attack knob 0 (0.5 ms, [`SampleStyle::attack_sec`]).
pub const PRESET_AMP_ATTACK_SEC: f32 = 0.002;
/// ASSUMED: fallback Amp decay Hold (`decay_sec >= 44`, see `synth_params::HOLD_DECAY_MS`).
/// Decoded samples use Hold as well (decay knob 127 in 203 of 213 factory layers).
pub const PRESET_AMP_DECAY_SEC: f32 = 45.0;
/// ASSUMED: fallback Amp release 0.3 s for a sound without a `\0sty` chunk.
pub const PRESET_AMP_RELEASE_SEC: f32 = 0.3;
/// ASSUMED: fallback Amp velocity at full sensitivity (`amp_velocity` 1.0, setting 3). Decoded
/// samples carry their own setting `0..=3` ([`SampleStyle::amp_velocity`]).
pub const PRESET_AMP_VELOCITY: f32 = 1.0;
/// ASSUMED: the panel has no Off state for the filter, so the GUI path writes the open end of the
/// cutoff knob, 15 kHz (`FREQ_MAX` of the panel pot). The manual (p.29) says the filter is turned
/// Off: [`SynthLayer::apply_sample_preset`] therefore also clears `filter_on`, the engine bypass.
pub const PRESET_CUTOFF_HZ: f32 = 15_000.0;
/// ASSUMED: fallback vibrato rate 5.5 Hz (the menu default of manual p.37) for a sound without a
/// `\0sty` chunk; a decoded sample writes its own rate (`+7`, 94.8 % of the factory layers).
pub const PRESET_VIBRATO_RATE_HZ: f32 = 5.5;

/// Values a normal sample load writes into the Amp envelope, Amp velocity and vibrato rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplePreset {
    pub attack_sec: f32,
    pub decay_sec: f32,
    pub release_sec: f32,
    /// Amp velocity setting `0..=3`.
    pub amp_velocity_setting: u8,
    pub vibrato_rate_hz: f32,
}

impl SamplePreset {
    /// The preset of a sample: its decoded `\0sty` chunk, or the `ASSUMED` constants.
    pub fn resolve(style: Option<&SampleStyle>) -> Self {
        match style {
            Some(s) => Self {
                attack_sec: s.attack_sec(),
                decay_sec: s.decay_sec(),
                release_sec: s.release_sec(),
                amp_velocity_setting: s.amp_velocity,
                vibrato_rate_hz: s.vibrato_rate_hz(),
            },
            None => Self {
                attack_sec: PRESET_AMP_ATTACK_SEC,
                decay_sec: PRESET_AMP_DECAY_SEC,
                release_sec: PRESET_AMP_RELEASE_SEC,
                amp_velocity_setting: 3,
                vibrato_rate_hz: PRESET_VIBRATO_RATE_HZ,
            },
        }
    }

    /// Amp velocity as the engine value `0.0..=1.0`.
    pub fn amp_velocity(&self) -> f32 {
        f32::from(self.amp_velocity_setting.min(3)) / 3.0
    }
}

impl SynthLayer {
    /// Writes the sample preset (manual p.29) of the loaded sample: its Amp envelope and velocity,
    /// filter Off (cutoff wide open, no resonance, drive, key tracking or envelope), LFO off, its
    /// vibrato rate. A layer without a sample, or a sample without a `\0sty` chunk, takes the
    /// `ASSUMED` constants.
    ///
    /// The oscillator, voice, pitch and arpeggiator settings are untouched.
    pub fn apply_sample_preset(&mut self) {
        // A program's stored strip knobs override the seconds below (`strip_path.rs`).
        self.strip_knobs = None;
        let p = SamplePreset::resolve(self.sample_sound.as_ref().and_then(|s| s.style.as_ref()));
        self.attack_sec = p.attack_sec;
        self.decay_sec = p.decay_sec;
        self.release_sec = p.release_sec;
        self.amp_velocity = p.amp_velocity();
        self.filter_on = false;
        self.cutoff_hz = PRESET_CUTOFF_HZ.min(0.49 * self.sample_rate);
        self.resonance = 0.0;
        self.filter_drive = 0.0;
        self.filter_env_amount = 0.0;
        self.filter_env_vel_amount = 0.0;
        self.kb_track = 0;
        self.lfo_amount = 0.0;
        self.vibrato_rate_hz = p.vibrato_rate_hz;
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

    fn styled(amp_velocity: u8, release_knob: u8, vibrato_rate_raw: u8) -> Arc<SynthSampleSound> {
        let mut sound =
            SynthSampleSound::new_synthetic("Styled", 60, &[0.0; 64], 48_000.0, None, 0);
        sound.style = Some(SampleStyle {
            amp_velocity,
            release_knob,
            vibrato_rate_raw,
        });
        Arc::new(sound)
    }

    #[test]
    fn each_sample_brings_its_own_amp_and_vibrato_preset() {
        let mut a = edited();
        a.load_sample_preset(Some(styled(1, 23, 43)));
        let mut b = edited();
        b.load_sample_preset(Some(styled(3, 72, 64)));
        assert_eq!((a.amp_velocity, b.amp_velocity), (1.0 / 3.0, 1.0));
        assert_eq!(a.release_sec, 0.05, "knob 23 = 50 ms");
        assert!(
            b.release_sec > 3.0 * a.release_sec,
            "knob 72 is much longer"
        );
        assert!((a.vibrato_rate_hz - 4.0315).abs() < 1e-3);
        assert!((b.vibrato_rate_hz - 5.0236).abs() < 1e-3);
        assert_eq!(a.attack_sec, 0.0005, "attack knob 0");
        assert!(a.decay_sec >= 44.0 && !a.filter_on, "Hold, filter Off");
    }

    #[test]
    fn a_sample_without_a_style_chunk_keeps_the_assumed_fallback() {
        let p = SamplePreset::resolve(None);
        assert_eq!(p.release_sec, PRESET_AMP_RELEASE_SEC);
        assert_eq!(p.amp_velocity(), PRESET_AMP_VELOCITY);
        assert_eq!(p.vibrato_rate_hz, PRESET_VIBRATO_RATE_HZ);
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
