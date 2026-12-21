//! SAMPLES option `Natural / No Dyn / Fast Atk` (manual p.29, PITCH/SMP right dial; audit gap G25,
//! `kSmpDynamic`).
//!
//! | Option | Behaviour |
//! |---|---|
//! | Natural | the recorded dynamics: velocity picks the velocity layer and scales the level |
//! | No Dyn | no velocity-controlled dynamics: every note plays like [`NO_DYN_VELOCITY`] |
//! | Fast Atk | the recorded attack is skipped: playback starts [`FAST_ATK_SKIP_SEC`] into the zone |
//!
//! The manual says No Dyn "deactivates" the sample's built-in dynamics (for example a velocity
//! controlled filter), which this engine only approximates by a fixed velocity. The stored
//! `kSmpDynamic` word (`0..=3`) is decoded and kept on a program load ([`SampleDynamics::from_stored`]);
//! what each value does is still `ASSUMED` from the manual wording, and the numbers below have no
//! source (OQ78). Confirm by tracing the ARM sample start offset and zone choice for the values on
//! the same `.nsmp4`.

use super::{LoadedSynthSample, SynthLayer};

/// SAMPLES dynamics option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SampleDynamics {
    /// Recorded dynamics (default).
    #[default]
    Natural,
    /// No velocity-controlled dynamics.
    NoDyn,
    /// Skip the natural attack of the recording.
    FastAtk,
    /// Stored value 3 (`kSmpDynamic` is a 2 bit field, `arm-edit-params.csv` row 361, range
    /// `0..=3`): both options. ASSUMED: the panel has three entries and the factory bank stores 3
    /// on 5 layers, all with a non-zero Amp attack, as the Fast Atk layers have.
    NoDynFastAtk,
}

impl SampleDynamics {
    /// Panel index `0..=3` (Natural, No Dyn, Fast Atk, both: the stored word of a program load);
    /// anything above is Natural.
    pub fn from_index(i: u8) -> Self {
        if i <= 3 {
            Self::from_stored(i)
        } else {
            Self::Natural
        }
    }

    /// The stored `kSmpDynamic` word `0..=3` of a program (bit 0 No Dyn, bit 1 Fast Atk).
    pub fn from_stored(v: u8) -> Self {
        match v & 3 {
            1 => Self::NoDyn,
            2 => Self::FastAtk,
            3 => Self::NoDynFastAtk,
            _ => Self::Natural,
        }
    }

    /// No velocity-controlled dynamics.
    pub fn no_dyn(self) -> bool {
        matches!(self, Self::NoDyn | Self::NoDynFastAtk)
    }

    /// The recorded attack is skipped.
    pub fn fast_atk(self) -> bool {
        matches!(self, Self::FastAtk | Self::NoDynFastAtk)
    }
}

/// ASSUMED: No Dyn plays every note as velocity 100 (a firm, not maximal, stroke), for the zone
/// choice, the amp velocity gain and the filter velocity alike.
pub const NO_DYN_VELOCITY: u8 = 100;
/// ASSUMED: Fast Atk starts 40 ms into the recording, past the hammer / bow noise of a typical
/// multisample attack and short enough to keep the body of the note.
pub const FAST_ATK_SKIP_SEC: f64 = 0.040;

impl SynthLayer {
    /// Velocity a sample note-on uses after the dynamics option.
    pub(super) fn sample_dyn_velocity(&self, velocity: u8) -> u8 {
        if self.sample_dynamics.no_dyn() {
            NO_DYN_VELOCITY
        } else {
            velocity
        }
    }

    /// Start position (zone samples) of a new sample voice after the dynamics option.
    pub(super) fn sample_dyn_start(&self, zone: &LoadedSynthSample) -> f64 {
        if !self.sample_dynamics.fast_atk() {
            return 0.0;
        }
        let skip = (FAST_ATK_SKIP_SEC * f64::from(zone.sample_rate)).floor();
        // Keep half of a short recording and never start past the loop end.
        let limit = zone.loop_end.unwrap_or(zone.pcm.len()).min(zone.pcm.len());
        skip.min(limit as f64 * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{SynthOscMode, SynthSampleSound};
    use std::sync::Arc;

    fn zone(amplitude: f32, vel_low: u8, vel_high: u8) -> LoadedSynthSample {
        let pcm: Vec<f32> = (0..48_000)
            .map(|i| amplitude * (i as f32 * 0.05).sin())
            .collect();
        LoadedSynthSample {
            root_key: 60,
            key_low: 0,
            key_high: 127,
            vel_low,
            vel_high,
            sample_rate: 48_000.0,
            pcm: pcm.into(),
            pcm_right: None,
            loop_start: None,
            loop_end: None,
            loop_crossfade: 0,
        }
    }

    fn layer(dynamics: SampleDynamics) -> SynthLayer {
        let sound = SynthSampleSound::from_zones("L", vec![zone(0.1, 1, 64), zone(0.4, 65, 127)]);
        let mut s = SynthLayer::new(48_000.0);
        s.osc_mode = SynthOscMode::Sample;
        s.load_sample(Some(Arc::new(sound)));
        s.sample_dynamics = dynamics;
        s
    }

    #[test]
    fn index_maps_the_three_panel_options() {
        assert_eq!(SampleDynamics::from_index(0), SampleDynamics::Natural);
        assert_eq!(SampleDynamics::from_index(1), SampleDynamics::NoDyn);
        assert_eq!(SampleDynamics::from_index(2), SampleDynamics::FastAtk);
        assert_eq!(SampleDynamics::from_index(3), SampleDynamics::NoDynFastAtk);
        assert_eq!(SampleDynamics::from_index(9), SampleDynamics::Natural);
    }

    #[test]
    fn the_stored_two_bit_word_maps_to_the_options_and_value_three_is_both() {
        let all: Vec<_> = (0..=3).map(SampleDynamics::from_stored).collect();
        assert_eq!(
            all,
            vec![
                SampleDynamics::Natural,
                SampleDynamics::NoDyn,
                SampleDynamics::FastAtk,
                SampleDynamics::NoDynFastAtk
            ]
        );
        assert_eq!(SampleDynamics::from_stored(4), SampleDynamics::Natural);
        assert!(all[3].no_dyn() && all[3].fast_atk());
        assert!(all[1].no_dyn() && !all[1].fast_atk());
    }

    #[test]
    fn both_options_together_ignore_velocity_and_skip_the_attack() {
        let mut s = layer(SampleDynamics::NoDynFastAtk);
        s.note_on(60, 20);
        assert_eq!(s.voices[0].sample_zone_idx, Some(1), "velocity 100 layer");
        assert_eq!(s.voices[0].sample_pos, 1920.0);
    }

    #[test]
    fn natural_keeps_velocity_layers_and_no_dyn_ignores_velocity() {
        let mut soft = layer(SampleDynamics::Natural);
        soft.note_on(60, 20);
        assert_eq!(soft.voices[0].sample_zone_idx, Some(0));
        let (mut a, mut b) = (layer(SampleDynamics::NoDyn), layer(SampleDynamics::NoDyn));
        a.note_on(60, 20);
        b.note_on(60, 127);
        assert_eq!(a.voices[0].sample_zone_idx, b.voices[0].sample_zone_idx);
        assert_eq!(a.voices[0].sample_zone_idx, Some(1));
        assert_eq!(a.voices[0].velocity, b.voices[0].velocity);
    }

    #[test]
    fn fast_attack_starts_inside_the_recording_only_for_fast_atk() {
        let mut nat = layer(SampleDynamics::Natural);
        nat.note_on(60, 100);
        assert_eq!(nat.voices[0].sample_pos, 0.0);
        let mut fast = layer(SampleDynamics::FastAtk);
        fast.note_on(60, 100);
        assert_eq!(fast.voices[0].sample_pos, 1920.0, "40 ms at 48 kHz");
    }

    #[test]
    fn fast_attack_never_starts_past_the_middle_of_a_short_zone() {
        let mut z = zone(0.1, 1, 127);
        z.pcm = vec![0.1f32; 1000].into();
        z.loop_end = Some(600);
        let mut s = SynthLayer::new(48_000.0);
        s.sample_dynamics = SampleDynamics::FastAtk;
        assert_eq!(s.sample_dyn_start(&z), 300.0);
    }
}
