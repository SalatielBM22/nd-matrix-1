//! The firmware's glide (opt-in `--synth-glide-law`, `docs/research/synth-glide-law.md`).
//!
//! PNO core 2 latches one step when a voice's target pitch changes and adds it once per pass until
//! the target is reached: `step = T(i) * (0.47 + 0.03 D)` semitones, `i = raw - 64` the Glide knob
//! and `D` the distance in semitones from the pitch the voice has at that moment.

use super::SynthLayer;
use crate::synth_params::glide_knob;

/// VERIFIED: `T(0)` and the ratio `T(i) / T(i + 1)` of the DSP rate table (word `0xB1259` of PNO
/// core 2), a geometric series within 4e-7 relative over `i = -63..=63`
/// (`tools/lle_glide_law.py table`).
const RATE_AT_KNOB_64: f64 = 0.005_094_088;
const RATE_RATIO: f64 = 1.035_048_33;
/// VERIFIED: the distance weight is `0.03` (word `0xE0034`, a constant of the image) and the fixed
/// part `0.5 - 0.03` (code at pc `0x1209e0`; measured movement in `data/synth-glide-law.csv`).
const BASE: f64 = 0.47;
const PER_SEMITONE: f64 = 0.03;
/// VERIFIED (D237): one pass is two frames at 43,402.34 Hz.
const PASSES_PER_SEC: f64 = 43_402.343_75 / 2.0;

/// Glide speed in semitones per second for a knob value `raw` (`0..=127`) and a note that has
/// `distance` semitones to go. `None` at `raw = 0`: the pitch jumps.
pub(super) fn rate_semitones_per_sec(raw: u8, distance: f32) -> Option<f32> {
    if raw == 0 {
        return None;
    }
    let table = RATE_AT_KNOB_64 * RATE_RATIO.powi(64 - i32::from(raw.min(127)));
    let step = table * (BASE + PER_SEMITONE * f64::from(distance.abs()));
    Some((step * PASSES_PER_SEC) as f32)
}

/// The Glide knob of a layer under `glide_law`.
#[derive(Debug, Clone, Copy)]
pub(super) struct FwGlide(u8);

impl FwGlide {
    /// Semitones per second for a voice moving from `from_hz` to `to_hz`; 0 when it jumps.
    pub(super) fn for_move(self, from_hz: f32, to_hz: f32) -> f32 {
        let distance = 12.0 * (to_hz / from_hz.max(1.0)).log2();
        rate_semitones_per_sec(self.0, distance).unwrap_or(0.0)
    }
}

impl SynthLayer {
    /// The raw knob behind `glide_sec` when the firmware law is on.
    pub(super) fn fw_glide(&self) -> Option<FwGlide> {
        let raw = (glide_knob(self.glide_sec) * 12.7).round() as u8;
        (self.glide_law && self.glide_sec > 0.0).then_some(FwGlide(raw))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_law_moves_the_pitch_as_the_dsp_did() {
        let csv = include_str!("../../../../docs/research/data/synth-glide-law.csv");
        let mut rows = 0;
        for line in csv.lines().skip(1) {
            let f: Vec<f64> = line.split(',').map(|v| v.parse().unwrap()).collect();
            let (raw, distance, passes, moved) = (f[0] as u8, f[1] as f32, f[2], f[3]);
            let rate = f64::from(rate_semitones_per_sec(raw, distance).unwrap());
            let got = rate * passes / PASSES_PER_SEC;
            assert!((got - moved).abs() < 0.011, "{line}: {got}");
            rows += 1;
        }
        assert!(rows >= 8, "{rows}");
    }

    #[test]
    fn a_layer_latches_the_firmware_speed_only_with_the_flag() {
        let mut s = SynthLayer::new(48_000.0);
        s.mono = true;
        s.glide_sec = 0.135; // knob 2.6, raw 33
        s.note_on(48, 100);
        s.note_on(72, 100);
        assert!(s.voices.iter().all(|v| v.glide_rate == 0.0));
        for _ in 0..20_000 {
            s.render_frame(); // the default glide lands on note 72
        }
        s.glide_law = true;
        s.note_on(48, 100);
        let v = s.voices.iter().find(|v| v.active).unwrap();
        let want = rate_semitones_per_sec(33, 24.0).unwrap();
        assert!(
            (v.glide_rate - want).abs() / want < 1e-3,
            "{}",
            v.glide_rate
        );
        for _ in 0..2400 {
            s.render_frame();
        }
        // 24 semitones at `want` (about 270 st/s) are not done after 50 ms
        let v = s.voices.iter().find(|v| v.active).unwrap();
        let gone = 12.0 * (v.freq_hz / v.target_freq_hz).log2();
        let left = 24.0 - want * 0.05;
        assert!((gone - left).abs() < 0.1, "{gone} {left}");
    }

    #[test]
    fn a_new_note_during_a_mono_glide_continues_from_the_sounding_pitch() {
        for (law, from_sounding) in [(true, true), (false, false)] {
            let mut s = SynthLayer::new(48_000.0);
            s.mono = true;
            s.glide_sec = 0.135;
            s.glide_law = law;
            s.note_on(48, 100);
            s.note_on(72, 100);
            for _ in 0..1200 {
                s.render_frame();
            }
            let before = s.voices.iter().find(|v| v.active).unwrap().freq_hz;
            let top = s.voices.iter().find(|v| v.active).unwrap().target_freq_hz;
            assert!(before < top * 0.9, "still gliding: {before} {top}");
            s.note_on(48, 100);
            let v = s.voices.iter().find(|v| v.active).unwrap();
            let want = if from_sounding { before } else { top };
            assert!((v.freq_hz - want).abs() < 0.01, "{law}: {}", v.freq_hz);
            if law {
                let left = 12.0 * (before / v.target_freq_hz).log2();
                let rate = rate_semitones_per_sec(33, left).unwrap();
                assert!((v.glide_rate - rate).abs() / rate < 1e-3);
            }
        }
    }

    #[test]
    fn knob_zero_jumps_and_wider_intervals_run_faster_but_take_longer() {
        assert_eq!(rate_semitones_per_sec(0, 12.0), None);
        let one = rate_semitones_per_sec(64, 12.0).unwrap();
        let two = rate_semitones_per_sec(64, -24.0).unwrap();
        assert!(two > one);
        let ratio = (24.0 / two) / (12.0 / one);
        assert!((ratio - 1.395).abs() < 0.01, "{ratio}");
    }
}
