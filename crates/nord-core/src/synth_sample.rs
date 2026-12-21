//! Pre-decoded multisample instruments for the Synth `SAMPLES` oscillator.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Timbre brightness damping curve for `SAMPLES` oscillator playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SampleTimbre {
    #[default]
    Off,
    Soft,
    Bright,
}

/// Pre-loaded single-zone multisample waveform ready for lock-free real-time synthesis.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedSynthSample {
    pub root_key: u8,
    pub key_low: u8,
    pub key_high: u8,
    /// Lowest key velocity (`1..=127`) that selects this zone (the `.nsmp4` map record velocity
    /// minimum; `1` for a zone that covers every velocity).
    pub vel_low: u8,
    /// Highest key velocity (`1..=127`) that selects this zone (the map record velocity maximum).
    pub vel_high: u8,
    pub sample_rate: f32,
    pub pcm: Arc<[f32]>,
    pub pcm_right: Option<Arc<[f32]>>,
    pub loop_start: Option<usize>,
    pub loop_end: Option<usize>,
    pub loop_crossfade: usize,
}

/// Pre-decoded playable multisample instrument for `SynthOscMode::Sample`.
#[derive(Debug, Clone, PartialEq)]
pub struct SynthSampleSound {
    pub name: String,
    pub zones: Vec<LoadedSynthSample>,
    /// Per-sample preset of the `.nsmp4` `\0sty` chunk (`None`: synthetic or chunk missing, the
    /// layer then uses the `ASSUMED` constants of `synth::sample_preset`).
    pub style: Option<crate::cbin::SampleStyle>,
}

impl SynthSampleSound {
    /// Creates a synthetic single-zone multisample fixture for deterministic rendering/tests.
    pub fn new_synthetic(
        name: &str,
        root_key: u8,
        pcm: &[f32],
        sample_rate: f32,
        loop_range: Option<(usize, usize)>,
        loop_crossfade: usize,
    ) -> Self {
        let (loop_start, loop_end) = match loop_range {
            Some((s, e)) if e > s && e <= pcm.len() => (Some(s), Some(e)),
            _ => (None, None),
        };
        Self {
            name: name.to_string(),
            zones: vec![LoadedSynthSample {
                root_key,
                key_low: 0,
                key_high: 127,
                vel_low: 1,
                vel_high: 127,
                sample_rate: sample_rate.max(8000.0),
                pcm: pcm.to_vec().into(),
                pcm_right: None,
                loop_start,
                loop_end,
                loop_crossfade,
            }],
            style: None,
        }
    }

    /// Creates a multi-zone sample sound from pre-decoded key/velocity zones.
    pub fn from_zones(name: &str, zones: Vec<LoadedSynthSample>) -> Self {
        Self {
            name: name.to_string(),
            zones,
            style: None,
        }
    }

    /// Parses and decodes a clean-room `.nsmp4` byte slice into a playable `SynthSampleSound`.
    pub fn from_nsmp4_bytes(bytes: &[u8]) -> Result<Self, crate::cbin::CbinError> {
        struct DecodedStrokeCache<'a> {
            id: u32,
            left: Arc<[f32]>,
            right: Option<Arc<[f32]>>,
            meta: &'a crate::cbin::Nsmp4DecodedStroke,
        }

        let inst = crate::cbin::Nsmp4Instrument::parse(bytes)?;
        let decoded = inst.decode_strokes(bytes)?;
        let mut by_id = Vec::with_capacity(decoded.len());
        for stroke in &decoded {
            let g = stroke.gain_linear();
            let left: Vec<f32> = stroke.left.iter().map(|&s| s * g).collect();
            let right: Option<Arc<[f32]>> = stroke
                .right
                .as_ref()
                .map(|r| r.iter().map(|&s| s * g).collect::<Vec<f32>>().into());
            by_id.push(DecodedStrokeCache {
                id: stroke.stroke_id,
                left: left.into(),
                right,
                meta: stroke,
            });
        }

        let mut zones = Vec::with_capacity(inst.zones.len());
        for z in &inst.zones {
            if let Some(entry) = by_id.iter().find(|e| e.id == z.stroke_id) {
                let root_key = if z.root_key > 0 {
                    z.root_key
                } else {
                    entry.meta.root_key
                };
                zones.push(LoadedSynthSample {
                    root_key,
                    key_low: z.key_low,
                    key_high: z.key_high,
                    vel_low: z.vel_low.max(1),
                    vel_high: z.vel_high.clamp(1, 127),
                    sample_rate: f32::from(entry.meta.sample_rate.max(8000)),
                    pcm: Arc::clone(&entry.left),
                    pcm_right: entry.right.clone(),
                    loop_start: entry.meta.loop_start,
                    loop_end: entry.meta.loop_end,
                    loop_crossfade: 0,
                });
            }
        }

        if zones.is_empty() {
            for entry in &by_id {
                zones.push(LoadedSynthSample {
                    root_key: entry.meta.root_key,
                    key_low: 0,
                    key_high: 127,
                    vel_low: 1,
                    vel_high: 127,
                    sample_rate: f32::from(entry.meta.sample_rate.max(8000)),
                    pcm: Arc::clone(&entry.left),
                    pcm_right: entry.right.clone(),
                    loop_start: entry.meta.loop_start,
                    loop_end: entry.meta.loop_end,
                    loop_crossfade: 0,
                });
            }
        }

        Ok(Self {
            name: inst.name,
            zones,
            style: inst.style,
        })
    }

    /// Resolves the zone index for a MIDI note and key velocity.
    ///
    /// Order: the first zone whose key range and velocity range both match; else the first zone
    /// covering the key whatever the velocity (a velocity gap in the map); else the nearest root,
    /// preferring zones whose velocity range matches.
    ///
    /// VERIFIED (data): every factory multisample has at least 2 distinct velocity ranges
    /// (`docs/research/synth-fast-engine-audit.md` s3, `sample.velocity_layers` 2 or more and
    /// `sample.velocity_partial_range` on 215 of 215 layers), read from the `.nsmp4` map records
    /// (`cbin/sample.rs`, `SampleZone::matches`). The stored `SmpDynamic` word (Natural / No Dyn /
    /// Fast Atk) reaches the layer on a program load (`synth/sample_dyn.rs`); the zone choice here
    /// does not depend on it, the layer substitutes the velocity for No Dyn before calling this.
    /// ASSUMED: the firmware picks by these ranges with a hard edge on the raw key velocity (no
    /// cross-fade, before the velocity curve); the ARM selection rule was not traced (audit G01,
    /// [synth-sample-kernel-rule](../../docs/research/synth-sample-kernel-rule.md)).
    pub(crate) fn zone_for(&self, note: u8, velocity: u8) -> Option<usize> {
        let playable = |z: &LoadedSynthSample| !z.pcm.is_empty();
        let in_key = |z: &LoadedSynthSample| note >= z.key_low && note <= z.key_high;
        let in_vel = |z: &LoadedSynthSample| velocity >= z.vel_low && velocity <= z.vel_high;
        let find = |want: &dyn Fn(&LoadedSynthSample) -> bool| {
            self.zones.iter().position(|z| playable(z) && want(z))
        };
        if let Some(pos) = find(&|z| in_key(z) && in_vel(z)).or_else(|| find(&|z| in_key(z))) {
            return Some(pos);
        }
        let nearest = |vel_matters: bool| {
            self.zones
                .iter()
                .enumerate()
                .filter(|(_, z)| playable(z) && (!vel_matters || in_vel(z)))
                .min_by_key(|(_, z)| (i16::from(z.root_key) - i16::from(note)).unsigned_abs())
                .map(|(i, _)| i)
        };
        nearest(true).or_else(|| nearest(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_sound_clamps_rate_and_validates_loop() {
        let pcm = [0.0, 0.5, -0.5, 0.25];
        let looped = SynthSampleSound::new_synthetic("loop", 60, &pcm, 100.0, Some((1, 3)), 0);
        assert_eq!(looped.zones[0].sample_rate, 8000.0);
        assert_eq!(looped.zones[0].loop_start, Some(1));
        assert_eq!(looped.zones[0].loop_end, Some(3));
        let bad = SynthSampleSound::new_synthetic("bad", 60, &pcm, 44_100.0, Some((3, 9)), 0);
        assert_eq!(bad.zones[0].loop_start, None);
        assert_eq!(bad.name, "bad");
    }

    #[test]
    fn zone_for_note_picks_the_zone_covering_or_nearest_to_the_note() {
        let zone = |root, lo, hi| LoadedSynthSample {
            root_key: root,
            key_low: lo,
            key_high: hi,
            vel_low: 1,
            vel_high: 127,
            sample_rate: 48_000.0,
            pcm: vec![0.0f32; 4].into(),
            pcm_right: None,
            loop_start: None,
            loop_end: None,
            loop_crossfade: 0,
        };
        let sound = SynthSampleSound::from_zones("two", vec![zone(48, 0, 59), zone(72, 60, 127)]);
        assert_eq!(sound.zone_for(40, 100), Some(0));
        assert_eq!(sound.zone_for(90, 100), Some(1));
        assert_eq!(
            SynthSampleSound::from_zones("none", vec![]).zone_for(60, 100),
            None
        );
    }

    fn layered_zone(root: u8, lo: u8, hi: u8, vel_low: u8, vel_high: u8) -> LoadedSynthSample {
        LoadedSynthSample {
            root_key: root,
            key_low: lo,
            key_high: hi,
            vel_low,
            vel_high,
            sample_rate: 48_000.0,
            pcm: vec![0.0f32; 4].into(),
            pcm_right: None,
            loop_start: None,
            loop_end: None,
            loop_crossfade: 0,
        }
    }

    #[test]
    fn zone_for_picks_the_velocity_layer_that_covers_the_key_velocity() {
        // two layers on the same keys: soft 1..=64, loud 65..=127 (the factory multisample shape)
        let sound = SynthSampleSound::from_zones(
            "layered",
            vec![
                layered_zone(60, 0, 127, 1, 64),
                layered_zone(60, 0, 127, 65, 127),
            ],
        );
        assert_eq!(sound.zone_for(60, 1), Some(0));
        assert_eq!(sound.zone_for(60, 64), Some(0));
        assert_eq!(sound.zone_for(60, 65), Some(1));
        assert_eq!(sound.zone_for(60, 127), Some(1));
    }

    #[test]
    fn zone_for_falls_back_to_the_key_when_the_velocity_ranges_leave_a_gap() {
        let sound = SynthSampleSound::from_zones(
            "gap",
            vec![
                layered_zone(60, 0, 127, 1, 40),
                layered_zone(60, 0, 127, 80, 127),
            ],
        );
        assert_eq!(
            sound.zone_for(60, 60),
            Some(0),
            "gap keeps the first key zone"
        );
    }

    #[test]
    fn zone_for_prefers_a_velocity_match_among_the_nearest_roots() {
        // no zone covers key 100: the nearest roots are 84 (soft only) and 72 (loud only)
        let sound = SynthSampleSound::from_zones(
            "far",
            vec![
                layered_zone(84, 60, 90, 1, 64),
                layered_zone(72, 40, 90, 65, 127),
            ],
        );
        assert_eq!(
            sound.zone_for(100, 100),
            Some(1),
            "loud layer despite the farther root"
        );
        assert_eq!(sound.zone_for(100, 10), Some(0));
    }

    #[test]
    fn sample_timbre_defaults_off() {
        assert_eq!(SampleTimbre::default(), SampleTimbre::Off);
    }
}
