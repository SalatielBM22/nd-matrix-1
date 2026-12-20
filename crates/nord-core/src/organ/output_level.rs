//! The organ output level law: one gain stage shared by every firmware organ path (Pipe bank,
//! `B3Wheels`, Vox) and the number the Legacy bus is compared against.
//!
//! Spec: `docs/specs/organ-engine.md` section 3.7. Research: `docs/research/organ-output-law.md`.
//!
//! The level the PNO core 1 chain leaves in its output lanes is `K * swell * level^2` times the
//! oracle-faithful bank output:
//!
//! | Factor | Source | Tag |
//! |---|---|---|
//! | `swell` word `520 v^2 / 2^23` | ARM sender `0xC0223B90` (edit id 2, `Fnc_Swell`, `v` in 0..127) | VERIFIED |
//! | layer level `(v / 127)^2` | ARM handler `0xC011AB8C` (`0xB1` / `0xB2`) | VERIFIED |
//! | `K`, the gain between the oracle lanes and the FX chain input | three video clips | EMPIRICAL |

use super::vox_source::OUTPUT_LEVEL as VOX_BAKED_SWELL;

/// Which level law the firmware organ paths use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputLevel {
    /// `Firmware` for a Pipe layer on the firmware bank (oracle lines 0.00 dB, video RMS +2.9 dB,
    /// D22), `Legacy` for every other source (`docs/research/organ-output-law.md` section 5).
    #[default]
    ModelDefault,
    /// The paths keep the levels they were built with (Legacy bus scale `0.08`, the Vox swell
    /// word of the boot, layer level applied linearly by the engine).
    Legacy,
    /// `K` times the swell word of the engine's pedal (neutral = full) on the oracle-faithful
    /// bank output, and the layer level squared by the engine.
    Firmware,
    /// The same structure as `Firmware` with the **verified chain** in place of the empirical `K`:
    /// the organ chain gain word [`ORGAN_CHAIN_GAIN_WORD`] (1.6) times the second organ word
    /// [`ORGAN_SECOND_GAIN_WORD`] (1.3, D189) times the FX output path ([`organ_chain_bus_gain`]),
    /// the engine unit read as the DAC fraction (ASSUMED). Opt-in (`--organ-level chain`): it
    /// lands the organ clips about 11 dB under the hardware (OQ24).
    Chain,
}

/// Default swell value of the boot (`Fnc_Swell`, `arm-edit-params.csv` default 100).
///
/// VERIFIED: the boot sends `v = 100` through the sender `0xC0223B90` (code hook on the callback
/// `0xC0223AEC`: arguments `(type 2, value 0x64)`), and `swell_word(100)` is `0x3F1EB100`, the
/// word the oracle gain bisection found (`organ-vox-click.md` section 3).
pub const SWELL_DEFAULT: u8 = 100;

/// The swell gain word the ARM sender `0xC0223B90` writes for the pedal value `v` (0..127):
/// `520 v^2 * 2^-23`, and `0x7FFFFF * 2^-23` for `v = 127`.
///
/// VERIFIED: disassembly (`r3 = (v * v * 65) << 3`, int to float with the `2^-23` scale of the
/// sender `0xC001FF18`, literal `0x7FFFFF` on the `v == 127` branch) and the boot word at
/// `v = 100`: `520 * 10000 * 2^-23 = 0.6198883 = 0x3F1EB100` (bit exact, test below).
pub fn swell_word(v: u8) -> f32 {
    let v = v.min(127);
    let n = if v == 127 {
        0x7F_FFFF
    } else {
        520 * u32::from(v) * u32::from(v)
    };
    n as f32 / 8_388_608.0
}

/// The gain the organ layer level `level` (0..1, `v / 127`) applies in the firmware: the handler
/// `0xC011AB8C` multiplies the q16 value by `1 / (127 * 65536)` and squares it.
///
/// VERIFIED: disassembly (`fmul` by `0x34010204` = 1.2014794e-7 = `1 / (127 * 65536)`, then
/// `fmul` of the result with itself, stored at `[table + 4 (7 layer + slot + 0x34)]`). A level of
/// zero stores the sentinel `-0.05` (`0xBD4CCCCD`) that mutes the layer; here it is 0.
pub fn layer_level_gain(level: f32) -> f32 {
    let x = level.clamp(0.0, 1.0);
    x * x
}

/// Gain between the oracle lanes (what `sharc-pass` and the Rust bank paths produce at swell and
/// layer level 1) and the FX chain input, `+8.9 dB`.
///
/// EMPIRICAL: the structure above is firmware, this scale is not. Needed gain on the three
/// hardware clips at swell 127 and the squared layer level: Vox `+9.9 dB` (video RMS -13.7 dB at
/// the boot swell word 0.6199, `+14.0 dB` needed, `-4.15 dB` of it the swell word), B3 `+11.3 dB`
/// (routing, tail, rotary drive in the firmware unit, level `0.795^2`), Pipe at most `+8.2 dB`
/// (the legacy bus is `+14.39 dB` over the ARM weight unit and the organ alone is `+8.5 dB` over
/// the clip, which also holds the synth). The spread is +-1.6 dB around 3.0 (K = 3: B3 -2.1, Vox -0.1, Pipe +3.5 dB); the clips fix neither
/// the performance velocity nor the pedal. 2.8 centres the RMS errors of the three clips (B3
/// -2.7, Vox -0.7, Pipe +2.9 dB). Open: the FX chain input trim of the organ unit.
///
/// Audit (D85, `organ-output-law.md` s6): `K` equals `ORGAN_CHAIN_GAIN_WORD * 0.3732 / 0.21875`
/// within 0.23 dB (test `k_is_within_a_quarter_db_of_the_chain_over_the_slew_gain`), but no word
/// of the ORG, PNO or FX images or of the ARM code scales the organ lanes by `1 / 0.21875`
/// (byte scan of the DSP images: `0x3E600000` and `0x40333333` occur only at non-word-aligned
/// offsets, i.e. inside packed code or data, never as a stored float), so the equality stays a
/// lead, not a derivation.
pub const ORGAN_BUS_GAIN: f32 = 2.8;

/// Engine gain on the Vox firmware lane (swell and level 1) under [`OutputLevel::Firmware`]:
/// the `K` of the Vox hardware clip, replacing the shared [`ORGAN_BUS_GAIN`] on that path (D292).
///
/// EMPIRICAL: fitted to ONE clip (`tools/emu_vs_hw.py`, segment `organ_vox`, program `tone 4`):
/// the lane is VERIFIED against the real LLE lane (D290, within 0.05 dB), so `K` is the
/// downstream recording fit. Per-note fits give 1.59 (confirmed notes) and 1.79 (Transkun
/// stream); 1.7 centres both within 0.6 dB (`docs/research/organ-vox-level.md`). The shared 2.8
/// reads +3.9 to +4.9 dB hot on this clip and the verified chain law (`1.6 * 1.3 * 0.3732`)
/// reads -6.0 to -6.8 dB low, so the hardware clip sits about 10 dB above the chain law (OQ24).
pub const VOX_BUS_GAIN: f32 = 1.7;

/// `+14.39 dB`: the Legacy drawbar bus `0.08` against the ARM weight unit `0.01526` (`L = 1`),
/// the factor the Legacy organ paths carry instead of [`ORGAN_BUS_GAIN`] and the level law.
///
/// ASSUMED: the Legacy `0.08` has no firmware source (`pipe-video-gap.md` section 1).
pub const LEGACY_BUS_OVER_UNIT: f32 = 0.08 / super::weights::UNIT_WEIGHT;

/// Organ chain gain word the layer sender `0xC023195C` writes to PNO core 1 (`DM 0xB2ECF`, `0xB2EDE`,
/// ...) for a layer level of 127 in every program whose Reverb GLOBAL is off: the layer word
/// `(v / 127)^2 = 1.0` times the scale cell `[mixer + 0x150]`.
///
/// VERIFIED (run): `tools/arm_master_level.py layer` in the settled ARM emulator reads
/// `1.6, 1.3, 1.0, ...` at the cells and sends `1.6` to `0xB2ECF`/`0xB2ED0` (organ slots 0 and 1
/// take cell 0 for both values of the mode flag `[mixer + layer + 0x5B8]`, the Reverb GLOBAL
/// state, `docs/research/piano-receiver-scale.md` s6). The DSP output is linear in the word
/// (`arm-boot-rederive.md` s1), so the oracle lanes at the image default 1.0 are 1.6 times low.
pub const ORGAN_CHAIN_GAIN_WORD: f32 = 1.6;

/// Second organ gain word the layer sender writes to PNO core 1 (`DM 0xB2FF0`, `0xB2FF1`) in
/// every organ program: `1.3`, the value of scale cell 1 (`[mixer + 0x154]`, ASSUMED link) at level 1.0. It multiplies the
/// lane after the chain word (D189): the oracle lane is linear in `0xB2EDE * 0xB2FF0 * 0xB301D`
/// (`0xB301D` is 1.0 in every captured program), and the earlier chain law missed it.
///
/// VERIFIED (run, D189): `arm_dsp_capture.py one` on `B3 Chords n Solo`, `B3 Jazz Split`,
/// `B3 Old Forest`, `Vintage Vox J3`, `Space Drama II`, `Cathedral Pipes` writes `0x3FA66666` to
/// `0xB2FF0` / `0xB2FF1` (sender `0xC022E3E8` / `0xC022E288`, tick 234); the piano programs
/// (`Velvet Grand`, `White Grand`) do not write those two words. `sharc-sys --pno --lane 2:0` with
/// the real boot and load streams: lane RMS `0.058359` as captured (`1.0119 * 1.3`), `0.044362`
/// with both words 1.0 (ratio 1.3155 = `1.0119 * 1.3`), zero with either word 0.
pub const ORGAN_SECOND_GAIN_WORD: f32 = 1.3;

/// Engine gain on an oracle-faithful organ bank output (swell and level 1) that follows the
/// verified chain: [`ORGAN_CHAIN_GAIN_WORD`] times [`ORGAN_SECOND_GAIN_WORD`] times the FX output
/// path `2 * 0.1866 = 0.3732` (VERIFIED run, `piano::downstream::fx_dac_fraction`), 0.776 (-2.2 dB;
/// 0.597 before the second word was found, D189).
///
/// ASSUMED: that the engine unit 1.0 is the DAC full scale (the piano peaks support it within
/// 2.7 dB; the organ clips need 13.4 dB more, OQ24).
pub fn organ_chain_bus_gain() -> f32 {
    ORGAN_CHAIN_GAIN_WORD * ORGAN_SECOND_GAIN_WORD * crate::piano::downstream::fx_dac_fraction(1.0)
}

impl super::OrganLayer {
    /// `true` when the drawbar weights are the smoothed firmware weights: `WeightMode::Firmware`,
    /// or a Pipe layer on the firmware bank under the [`OutputLevel::Firmware`] law (the bank and
    /// mix stage match the oracle on every line in both weight modes, `pipe_lines.rs`, so the law
    /// takes the weight mode whose scale is the verified ARM unit).
    pub(super) fn firmware_weights(&self) -> bool {
        use super::{OrganModel, ToneWheelSource, WeightMode};
        self.weight_mode == WeightMode::Firmware
            || (self.level_law().is_firmware_law()
                && matches!(self.model, OrganModel::Pipe1 | OrganModel::Pipe2)
                && self.effective_tone_source() == ToneWheelSource::Firmware)
    }

    /// The level law in force: `Firmware` or `Legacy`, with [`OutputLevel::ModelDefault`]
    /// resolved (Pipe on the firmware bank takes the firmware law).
    pub fn level_law(&self) -> OutputLevel {
        use super::{OrganModel, ToneWheelSource};
        match self.output_level {
            OutputLevel::ModelDefault => {
                let pipe = matches!(self.model, OrganModel::Pipe1 | OrganModel::Pipe2)
                    && self.effective_tone_source() == ToneWheelSource::Firmware;
                let vox = self.model == OrganModel::Vox
                    && self.effective_tone_source() == ToneWheelSource::Vox;
                // D225: the B3 generator carries the shared firmware bus gain `K`
                let b3 = self.model == OrganModel::B3
                    && self.effective_tone_source() == ToneWheelSource::B3Wheels;
                if pipe || vox || b3 {
                    OutputLevel::Firmware
                } else {
                    OutputLevel::Legacy
                }
            }
            law => law,
        }
    }
}

impl OutputLevel {
    /// Multiplier on a firmware path whose own output is at swell and layer level 1 (the weight
    /// mix, the `B3Wheels` sum).
    pub fn bus_gain(self) -> f32 {
        match self {
            Self::Legacy | Self::ModelDefault => 1.0,
            Self::Firmware => ORGAN_BUS_GAIN,
            Self::Chain => organ_chain_bus_gain(),
        }
    }

    /// `true` for the laws that use the firmware weights and the squared layer level.
    pub fn is_firmware_law(self) -> bool {
        matches!(self, Self::Firmware | Self::Chain)
    }

    /// Multiplier on the Vox output, which already carries the boot swell word.
    pub fn vox_gain(self) -> f32 {
        match self {
            Self::Legacy | Self::ModelDefault => 1.0,
            Self::Firmware => VOX_BUS_GAIN / VOX_BAKED_SWELL,
            Self::Chain => organ_chain_bus_gain() / VOX_BAKED_SWELL,
        }
    }

    /// Gain the engine applies for an organ layer level (linear in the Legacy law).
    pub fn layer_gain(self, level: f32) -> f32 {
        match self {
            Self::Legacy | Self::ModelDefault => level,
            Self::Firmware | Self::Chain => layer_level_gain(level),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_law_is_the_model_default_for_pipe_vox_and_b3() {
        // `--organ-level firmware` is dead for these models (bean ns4-juei): the default already is it.
        use crate::organ::{OrganLayer, OrganModel, ToneWheelSource};
        for (model, src) in [
            (OrganModel::Pipe1, ToneWheelSource::Firmware),
            (OrganModel::Vox, ToneWheelSource::Vox),
            (OrganModel::B3, ToneWheelSource::B3Wheels),
        ] {
            let mut o = OrganLayer::new(48_000.0);
            o.model = model;
            o.tonewheel_source = src;
            assert_eq!(o.level_law(), OutputLevel::Firmware, "{model:?}");
            o.output_level = OutputLevel::Firmware;
            assert_eq!(o.level_law(), OutputLevel::Firmware, "{model:?}");
        }
    }

    #[test]
    fn swell_word_is_the_boot_word_at_the_default_pedal() {
        // VERIFIED: the boot writes 0x3F1EB100 for Fnc_Swell = 100
        let w = swell_word(SWELL_DEFAULT);
        assert_eq!(w.to_bits(), 0x3F1E_B100);
        assert!((w - 0.619_888_3).abs() < 1e-7);
        assert!(
            (w - VOX_BAKED_SWELL).abs() < 2e-5,
            "the Vox constant is this word"
        );
    }

    #[test]
    fn swell_word_is_full_scale_at_127_and_squares_in_between() {
        assert!((swell_word(127) - 1.0).abs() < 1e-6);
        assert_eq!(swell_word(0), 0.0);
        let ratio = swell_word(64) / swell_word(32);
        assert!((ratio - 4.0).abs() < 1e-5, "{ratio}");
        assert_eq!(swell_word(200), swell_word(127));
    }

    #[test]
    fn layer_level_gain_squares_the_level() {
        assert_eq!(layer_level_gain(0.0), 0.0);
        assert_eq!(layer_level_gain(1.0), 1.0);
        // program default 101 / 127 = 0.795, the squared level the B3 program carries
        assert!((layer_level_gain(101.0 / 127.0) - 0.632_463).abs() < 1e-5);
        assert_eq!(layer_level_gain(-1.0), 0.0);
        assert_eq!(layer_level_gain(2.0), 1.0);
    }

    #[test]
    fn legacy_is_unity_and_firmware_is_the_bus_gain() {
        assert_eq!(OutputLevel::Legacy.bus_gain(), 1.0);
        assert_eq!(
            OutputLevel::ModelDefault.bus_gain(),
            1.0,
            "resolved by level_law first"
        );
        assert_eq!(OutputLevel::Legacy.vox_gain(), 1.0);
        assert_eq!(OutputLevel::Legacy.layer_gain(0.8), 0.8);
        assert_eq!(OutputLevel::Firmware.bus_gain(), ORGAN_BUS_GAIN);
        let vox = OutputLevel::Firmware.vox_gain();
        assert!(
            (vox * VOX_BAKED_SWELL - VOX_BUS_GAIN).abs() < 1e-6,
            "swell word removed, Vox K (D292), not the shared 2.8"
        );
        assert!((OutputLevel::Firmware.layer_gain(0.5) - 0.25).abs() < 1e-7);
    }

    #[test]
    fn chain_law_is_the_verified_word_times_the_fx_path() {
        // 1.6 (0xB2ECF family) * 1.3 (0xB2FF0) * 2 * 0.1866 (DM 0xB651A) = 0.7763
        let g = OutputLevel::Chain.bus_gain();
        assert!((g - 1.6 * 1.3 * 0.373_2).abs() < 3e-4, "{g}");
        assert!((g - organ_chain_bus_gain()).abs() < 1e-9);
        assert!(g < OutputLevel::Firmware.bus_gain() / 3.0, "11 dB under K");
        let vox = OutputLevel::Chain.vox_gain();
        assert!(
            (vox * VOX_BAKED_SWELL - g).abs() < 1e-6,
            "swell word removed"
        );
        assert!((OutputLevel::Chain.layer_gain(0.5) - 0.25).abs() < 1e-7);
        assert!(OutputLevel::Chain.is_firmware_law() && OutputLevel::Firmware.is_firmware_law());
        assert!(!OutputLevel::Legacy.is_firmware_law());
    }

    #[test]
    fn firmware_level_switches_a_pipe_layer_to_the_firmware_weights() {
        use super::super::{OrganLayer, OrganModel};
        let mut o = OrganLayer::new(48_000.0);
        o.model = OrganModel::Pipe2;
        assert!(
            o.firmware_weights(),
            "Pipe on the firmware bank is the model default"
        );
        o.output_level = OutputLevel::Legacy;
        assert!(!o.firmware_weights());
        o.output_level = OutputLevel::Firmware;
        assert!(o.firmware_weights());
        o.model = OrganModel::B3;
        assert!(!o.firmware_weights(), "B3 keeps its own weight path");
        o.output_level = OutputLevel::ModelDefault;
        // D225: B3 on the B3Wheels default takes the firmware law, the opt-out the Legacy one
        assert_eq!(o.level_law(), OutputLevel::Firmware);
        o.legacy_b3 = true;
        assert_eq!(o.level_law(), OutputLevel::Legacy);
        o.model = OrganModel::Pipe1;
        assert_eq!(o.level_law(), OutputLevel::Firmware);
    }

    #[test]
    fn firmware_level_scales_a_pipe_chord_by_the_unit_and_bus_gain() {
        use super::super::{OrganLayer, OrganModel};
        let render = |level: OutputLevel| {
            let mut o = OrganLayer::new(48_000.0);
            o.model = OrganModel::Pipe2;
            o.rotary_enabled = false;
            o.key_click_enabled = false;
            o.output_level = level;
            o.note_on(60);
            let mut peak = 0.0f32;
            for _ in 0..24_000 {
                peak = peak.max(o.render_frame()[0].abs());
            }
            peak
        };
        let (legacy, firmware) = (render(OutputLevel::Legacy), render(OutputLevel::Firmware));
        let expect = LEGACY_BUS_OVER_UNIT.recip() * ORGAN_BUS_GAIN;
        assert!(legacy > 0.0 && firmware > 0.0);
        let ratio = firmware / legacy;
        assert!(
            (ratio / expect - 1.0).abs() < 0.2,
            "ratio {ratio} expect {expect}"
        );
    }

    #[test]
    fn engine_squares_the_organ_layer_level_under_the_firmware_law() {
        use crate::engine::Stage4Engine;
        use crate::midi::MidiEvent;
        let rms = |level: OutputLevel| {
            let mut e = Stage4Engine::new(48_000.0);
            for l in e.layer_levels.iter_mut() {
                l.base = 0.0; // the synth layers answer the same key
            }
            e.layer_levels[0].base = 0.5;
            e.organ_a.output_level = level;
            e.organ_a.legacy_b3 = true; // the Legacy B3 source, so only the level law differs
            e.organ_a.rotary_enabled = false;
            e.organ_a.key_click_enabled = false;
            e.handle_midi(MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 8,
            });
            let acc: f32 = (0..24_000).map(|_| e.render_frame()[0].powi(2)).sum();
            (acc / 24_000.0).sqrt()
        };
        let (legacy, firmware) = (rms(OutputLevel::Legacy), rms(OutputLevel::Firmware));
        assert!(legacy > 1e-6, "the organ layer is audible");
        let ratio = firmware / legacy;
        assert!(
            (ratio - 0.5).abs() < 0.02,
            "0.25 / 0.5 expected, got {ratio}"
        );
    }

    #[test]
    fn k_is_within_a_quarter_db_of_the_chain_over_the_slew_gain() {
        // 0.21875 = 0.25 * 0.875, the SMP slew hold gain of the piano (smp-slew.md s6)
        // the lead of D72 with the first organ word only; D189: the second word 1.3 breaks it
        let lead =
            ORGAN_CHAIN_GAIN_WORD * crate::piano::downstream::fx_dac_fraction(1.0) / 0.218_75;
        let db = 20.0 * (ORGAN_BUS_GAIN / lead).log10();
        assert!((lead - 2.729).abs() < 0.01, "{lead}");
        assert!(db.abs() < 0.25, "{db} dB");
        let full = organ_chain_bus_gain() / 0.218_75;
        let full_db = 20.0 * (ORGAN_BUS_GAIN / full).log10();
        assert!((full - 3.548).abs() < 0.01, "{full}");
        assert!((-2.2..-2.0).contains(&full_db), "{full_db} dB");
    }

    #[test]
    fn second_organ_word_is_1_3_and_b3_word_is_level_squared_times_1_6() {
        // VERIFIED (capture): B3 Chords n Solo writes 0x3F81874A to 0xB2ECF, layer level 101 / 127
        let word = f32::from_bits(0x3F81_874A);
        let expected = ORGAN_CHAIN_GAIN_WORD * layer_level_gain(101.0 / 127.0);
        assert!((word - expected).abs() < 2e-7, "{word} {expected}");
        // ... and 0x3FA66666 (1.3) to 0xB2FF0 in every organ program
        assert_eq!(f32::from_bits(0x3FA6_6666), ORGAN_SECOND_GAIN_WORD);
        // oracle lane RMS, B3 8 keys (`sharc-sys --pno --lane 2:0`): as captured / both words 1.0
        let ratio = 0.058_359_f32 / 0.044_362;
        assert!(
            (ratio - word * ORGAN_SECOND_GAIN_WORD).abs() < 2e-3,
            "{ratio}"
        );
    }

    #[test]
    fn legacy_bus_is_14_4_db_over_the_weight_unit() {
        let db = 20.0 * LEGACY_BUS_OVER_UNIT.log10();
        assert!((db - 14.39).abs() < 0.01, "{db}");
    }

    #[test]
    fn vox_default_takes_the_firmware_law_with_its_own_k_and_legacy_vox_opts_out() {
        use crate::organ::{OrganModel, ToneWheelSource};
        let mut o = crate::organ::OrganLayer::new(48_000.0);
        o.model = OrganModel::Vox;
        assert_eq!(o.effective_tone_source(), ToneWheelSource::Vox);
        assert_eq!(o.level_law(), OutputLevel::Firmware);
        // EMPIRICAL K of the Vox clip, not the shared 2.8
        assert_eq!(VOX_BUS_GAIN, 1.7);
        assert!((OutputLevel::Firmware.vox_gain() * VOX_BAKED_SWELL - VOX_BUS_GAIN).abs() < 1e-6);
        o.legacy_vox = true;
        assert_eq!(o.effective_tone_source(), ToneWheelSource::Legacy);
        assert_eq!(o.level_law(), OutputLevel::Legacy);
        // an explicit source or level wins over the model default
        o.legacy_vox = false;
        o.output_level = OutputLevel::Legacy;
        assert_eq!(o.level_law(), OutputLevel::Legacy);
        o.output_level = OutputLevel::ModelDefault;
        o.tonewheel_source = ToneWheelSource::Legacy;
        assert_eq!(o.level_law(), OutputLevel::Legacy);
    }
}
