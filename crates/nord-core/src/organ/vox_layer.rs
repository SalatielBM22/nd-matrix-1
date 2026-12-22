//! `OrganLayer` glue of the Vox tone source (`ToneWheelSource::Vox`, model `Vox`).
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.7. The held keys select the oscillator weights
//! (`vox_keys`: four footage rows per key at the default program's level, no velocity), the
//! vibrato / chorus setting selects the vibrato depth of the bank's pitch LFO (the bank has no
//! delay-line scanner), and the key click and the rotary speaker stay as in the other paths.
//! Drawbars 1 to 7 set the footage levels, drawbar 9 is the tone / wave word (output stage gain
//! targets, `docs/research/organ-vox-tone.md`); drawbar 8 and the percussion do not act on this
//! source (`docs/research/organ-vox-start-state.md` section 4).

use super::types::ScannerMode;
use super::vibrato_bank::clamp_fine_tune;
use super::vox_keys;
use super::{OrganLayer, ToneWheelSource};

/// VERIFIED: the three vibrato depth words the ARM writes to `DM(0xE20E3)` for the Vox vibrato
/// types, `0xE464 << 8`, `0x1782D << 8`, `0x240B7 << 8` as fractions of `2^31`: 0.70 %, 1.15 %,
/// 1.76 % peak pitch deviation (`docs/research/organ-post-stage.md` section 3.1).
pub(super) const VOX_DEPTHS: [f32; 3] = [
    (0xE464u32 << 8) as f32 / 2_147_483_648.0,
    (0x1782Du32 << 8) as f32 / 2_147_483_648.0,
    (0x240B7u32 << 8) as f32 / 2_147_483_648.0,
];

/// Vibrato depth (pitch fraction) for the layer's vibrato / chorus setting.
///
/// VERIFIED: V1..V3 are the Vox types 0..2 (the firmware edit `0x169` picks the depth word in
/// that order, `docs/research/organ-tone-source.md`; a program stores it at organ bit 133).
/// ASSUMED: C1..C3 use the same three depths. They only arise because the engine carries the six
/// B3 types (the default takes the B3 type of the program; `--vox-vibrato-program on` takes the
/// Vox type).
pub(super) fn vox_depth(mode: ScannerMode) -> f32 {
    match mode {
        ScannerMode::Off => 0.0,
        ScannerMode::V1 | ScannerMode::C1 => VOX_DEPTHS[0],
        ScannerMode::V2 | ScannerMode::C2 => VOX_DEPTHS[1],
        ScannerMode::V3 | ScannerMode::C3 => VOX_DEPTHS[2],
    }
}

impl OrganLayer {
    /// `true` when the Vox bank is the tone source in force.
    pub(super) fn vox_active(&self) -> bool {
        self.effective_tone_source() == ToneWheelSource::Vox
    }

    /// One stereo frame of the Vox path: bank and output stage, key click, rotary speaker.
    pub(super) fn render_vox_frame(&mut self, inv_fs: f32) -> [f32; 2] {
        if self.vox.sample_rate() != self.sample_rate {
            self.vox.set_sample_rate(self.sample_rate);
        }
        self.vox
            .set_fine_cents(clamp_fine_tune(self.effective_fine_cents()));
        self.vox.set_tone(self.drawbars[8]);
        // a key drives the rows `fold(key - 36 + SLOT_OFFSETS[slot])` of the default footage
        // slots with their level and no velocity (`vox_keys`, VERIFIED, keydown-zones.md s5)
        let shift = i32::from(self.octave_shift.clamp(-2, 2)) * 12;
        let levels = vox_keys::levels_from_drawbars(&self.drawbars);
        let mut targets =
            *self
                .vox_timeline
                .step(&self.held_notes, shift, &levels, self.sample_rate);
        for t in &mut targets {
            *t *= self.weight_level * self.level_law().vox_gain();
        }
        let dry = self.vox.render(&targets, vox_depth(self.scanner_mode));
        // No key click on the firmware path: the weight steps of the ARM timeline are the attack
        // (docs/research/organ-vox-click.md).
        if self.active_key_count == 0 && self.vox.is_idle() {
            return [0.0, 0.0];
        }
        if self.rotary_enabled {
            self.process_rotary(dry, inv_fs)
        } else {
            [dry, dry]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::OrganModel;

    fn vox_layer() -> OrganLayer {
        let mut o = OrganLayer::new(48_000.0);
        o.model = OrganModel::Vox;
        o.tonewheel_source = ToneWheelSource::Vox;
        o.rotary_enabled = false;
        o.key_click_enabled = false;
        o
    }

    #[test]
    fn depths_are_the_verified_peak_pitch_fractions() {
        assert!((VOX_DEPTHS[0] - 0.00697).abs() < 1e-5);
        assert!((VOX_DEPTHS[1] - 0.01148).abs() < 1e-5);
        assert!((VOX_DEPTHS[2] - 0.01760).abs() < 1e-5);
        assert_eq!(vox_depth(ScannerMode::Off), 0.0);
        assert_eq!(vox_depth(ScannerMode::C2), VOX_DEPTHS[1]);
        assert_eq!(vox_depth(ScannerMode::V3), VOX_DEPTHS[2]);
    }

    #[test]
    fn explicit_source_only_applies_to_the_vox_model() {
        let mut o = vox_layer();
        assert!(o.vox_active());
        o.model = OrganModel::B3;
        assert!(!o.vox_active());
        assert_eq!(OrganLayer::new(48_000.0).effective_tone_source(), {
            // the default model (B3) takes the B3 generator since D225
            ToneWheelSource::B3Wheels
        });
    }

    #[test]
    fn silent_without_keys_and_audible_with_a_key() {
        let mut o = vox_layer();
        for _ in 0..2000 {
            assert_eq!(o.render_frame(), [0.0, 0.0]);
        }
        o.note_on(60);
        let mut peak = 0.0f32;
        for _ in 0..24_000 {
            let [l, r] = o.render_frame();
            assert!(l.is_finite() && l == r);
            peak = peak.max(l.abs());
        }
        assert!(peak > 0.02 && peak < 0.2, "peak {peak}");
        o.note_off(60);
        let mut last = [1.0, 1.0];
        for _ in 0..300_000 {
            last = o.render_frame();
        }
        assert_eq!(last, [0.0, 0.0]);
    }

    #[test]
    fn measured_tick_sends_the_footages_within_3_ms_and_the_legacy_tick_has_sent_none() {
        // Energy of samples 100..144 (2.1 to 3.0 ms after the key): the measured timeline has
        // sent all four footages by 1.96 ms, the legacy 1 ms tick only the 16' (at 3 ms).
        let energy = |measured: bool| {
            let mut o = vox_layer();
            o.set_measured_tick(measured);
            o.note_on(60);
            let x: Vec<f32> = (0..144).map(|_| o.render_frame()[0]).collect();
            x[100..].iter().map(|v| v * v).sum::<f32>()
        };
        let (m, l) = (energy(true), energy(false));
        assert!(m > 0.0 && l == 0.0, "measured {m}, legacy {l}");
    }

    #[test]
    fn octave_shift_moves_the_oscillator_and_vibrato_follows_the_scanner_setting() {
        let render = |shift: i8, mode: ScannerMode| {
            let mut o = vox_layer();
            o.octave_shift = shift;
            o.scanner_mode = mode;
            o.note_on(60);
            (0..9600).map(|_| o.render_frame()[0]).collect::<Vec<_>>()
        };
        let plain = render(0, ScannerMode::Off);
        let shifted = render(1, ScannerMode::Off);
        let vib = render(0, ScannerMode::V3);
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>();
        assert!(
            diff(&plain, &shifted) > 10.0,
            "octave shift changes the note"
        );
        assert!(diff(&plain, &vib) > 5.0, "vibrato changes the waveform");
        assert_eq!(plain, render(0, ScannerMode::Off), "deterministic");
    }

    #[test]
    fn keys_fold_by_octaves_and_the_top_keys_sound_the_sine_bank() {
        // note 120: every default slot lands on rows 84..95, the 36-sine bank buckets
        let mut o = vox_layer();
        o.note_on(120);
        let peak = (0..24_000)
            .map(|_| o.render_frame()[0].abs())
            .fold(0.0f32, f32::max);
        assert!(peak > 0.001, "{peak}");
        // note 10 folds its rows up by octaves onto note oscillators and sounds
        let mut o = vox_layer();
        o.note_on(10);
        let peak = (0..24_000)
            .map(|_| o.render_frame()[0].abs())
            .fold(0.0f32, f32::max);
        assert!(peak > 0.005, "{peak}");
    }

    #[test]
    fn drawbars_add_footages_and_the_attack_is_the_weight_timeline_not_a_click() {
        let render = |db: [u8; 9], measured: bool| {
            let mut o = vox_layer();
            o.set_measured_tick(measured);
            o.drawbars = db;
            o.note_on(48);
            (0..4800).map(|_| o.render_frame()[0]).collect::<Vec<_>>()
        };
        let base = render([8, 8, 8, 8, 0, 0, 0, 0, 0], true);
        let more = render([8, 8, 8, 8, 8, 8, 8, 0, 0], true);
        let diff: f32 = base.iter().zip(&more).map(|(a, b)| (a - b).abs()).sum();
        assert!(diff > 0.5, "{diff}");
        // measured tick: nothing sounds before the first tick, the 16' arrives at 3 interrupts
        // (0.125 ms, 6 samples), so the key sounds well inside the first 100 samples
        assert!(base[..4].iter().all(|&v| v == 0.0));
        assert!(base[..100].iter().any(|&v| v != 0.0));
        // legacy 1 ms tick: the 16' arrives at 3 ms (144 samples)
        let legacy = render([8, 8, 8, 8, 0, 0, 0, 0, 0], false);
        assert!(legacy[..100].iter().all(|&v| v == 0.0));
        assert!(legacy[300..].iter().any(|&v| v != 0.0));
    }

    #[test]
    fn drawbar_9_is_the_tone_word_and_brightens_the_vox_without_changing_the_footages() {
        let run = |tone: u8| {
            let mut o = vox_layer();
            o.drawbars = [8, 8, 8, 8, 0, 0, 0, 0, tone];
            o.note_on(60);
            (0..24_000).map(|_| o.render_frame()[0]).collect::<Vec<_>>()
        };
        // second difference ~ 12 dB / octave: it weighs the 1.5 to 8 kHz content of the tail
        let hf = |x: &[f32]| {
            x[12_000..]
                .windows(3)
                .map(|w| (w[2] - 2.0 * w[1] + w[0]).powi(2))
                .sum::<f32>()
        };
        let (flat, bright) = (run(0), run(4));
        assert!(
            hf(&bright) > 3.0 * hf(&flat),
            "{} vs {}",
            hf(&bright),
            hf(&flat)
        );
        assert!(flat.iter().all(|v| v.is_finite()) && bright.iter().all(|v| v.is_finite()));
    }

    /// RMS in dBFS of a held C4 (drawbars `8 8 8 4 2 2 0 3 4`, no rotary, no key click) over
    /// 0.0875 to 0.2375 s after the note-on at 48 kHz, with the level law `law`. This is the
    /// window of [`LLE_LANE_RMS_DB`] (0.0875 to 0.2375 s after the first sound).
    fn held_rms_db(law: crate::organ::OutputLevel) -> f64 {
        let mut o = vox_layer();
        o.output_level = law;
        o.drawbars = [8, 8, 8, 4, 2, 2, 0, 3, 4];
        o.note_on(60);
        let x: Vec<f32> = (0..11_400).map(|_| o.render_frame()[0]).collect();
        let w = &x[4_200..];
        let ms = w.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / w.len() as f64;
        10.0 * ms.log10()
    }

    /// VERIFIED (run): the real firmware lane of PNO core 1. Scenario: `lle_golden --dir <dir>
    /// --scenario pno-key --ticks 12000 --wav <out>` with no `NS4_LLE_*` route variable, the
    /// Vintage Vox J3 EEPROM (`tools/make_program_eeprom.py`), real ARM and SHARC images; the
    /// golden plays note 60 velocity 100, on at tick 1500, off at 7500 (24,000 ticks = 1 s), first
    /// sound at 0.0625 s. File `pno-key_12000_pno1.wav` (43,402 Hz, L = R), RMS over 0.0875 to
    /// 0.2375 s after the first sound (0.15 to 0.3 s of the file): -33.45 dBFS; the same file read
    /// over 0.0 to 0.5 s (silent pre-roll and release included) is -36.60 dBFS, peak -24.25 dBFS
    /// (`docs/research/organ-vox-level.md` s2). The lane is not committed (derived, local run).
    const LLE_LANE_RMS_DB: f64 = -33.45;

    #[test]
    fn the_vox_bank_times_the_arm_chain_words_and_boot_swell_is_the_real_firmware_lane() {
        // lane = bank * swell word (0.6199, pedal 100) * 1.6 * 1.3; `Legacy` is the bank times
        // the baked swell word, so the lane is `Legacy` plus the two chain words
        let words_db = 20.0
            * f64::from(
                crate::organ::output_level::ORGAN_CHAIN_GAIN_WORD
                    * crate::organ::output_level::ORGAN_SECOND_GAIN_WORD,
            )
            .log10();
        let native = held_rms_db(crate::organ::OutputLevel::Legacy) + words_db;
        assert!(
            (native - LLE_LANE_RMS_DB).abs() < 0.05,
            "{native} vs {LLE_LANE_RMS_DB}"
        );
        // the verified chain adds the FX output path 0.3732 and drops the pedal 100
        let chain = held_rms_db(crate::organ::OutputLevel::Chain);
        let expect = held_rms_db(crate::organ::OutputLevel::Legacy)
            + 20.0 * f64::from(crate::organ::OutputLevel::Chain.vox_gain()).log10();
        assert!((chain - expect).abs() < 0.01, "{chain} vs {expect}");
    }

    #[test]
    fn a_key_sounds_four_footages_with_no_velocity() {
        let render = |gain: f32| {
            let mut o = vox_layer();
            o.note_on_with_gain(60, gain);
            (0..12_000).map(|_| o.render_frame()[0]).collect::<Vec<_>>()
        };
        // VERIFIED (keydown-zones.md s4): the Vox key-down carries no velocity
        assert_eq!(render(0.3), render(1.0));
    }

    #[test]
    fn rotary_and_key_click_stay_finite() {
        let mut o = vox_layer();
        o.rotary_enabled = true;
        o.key_click_enabled = true;
        o.note_on(48);
        o.note_on(67);
        for _ in 0..24_000 {
            let [l, r] = o.render_frame();
            assert!(l.is_finite() && r.is_finite() && l.abs() < 2.0);
        }
    }
}
