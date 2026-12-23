//! The opt-in switch that routes the engine's FX parameters through the firmware closed forms.

/// Which firmware-derived behaviours a [`super::LayerFxChain`] uses. `Default` is [`Self::DEFAULT`]:
/// only `amp` is on (the one switch verified end to end, D22); [`Self::OFF`] restores the engine
/// paths everywhere.
///
/// Status of each switch (`docs/specs/effects-and-routing.md` s4.0c):
///
/// * `delay_laws`: the delay's send and dry gains follow `kDlyMix` (`fw_map::delay_send`,
///   `delay_dry`; VERIFIED words, EMPIRICAL roles) instead of the engine's `dry + wet * mix`.
///   The feedback law (`v / 127`) equals the engine scale, so only the `0.95` stability clamp
///   remains.
/// * `delay_time`: the free-running delay time follows the firmware law of `kDlyRateClkDiv`
///   (`fw_delay_time`: 14 bit value to `c[0x15]` samples, first echo `c[0x15] + 2` samples
///   later). Both halves VERIFIED (ARM harness, `sharc-fx` oracle). It needs
///   `LayerFxChain::delay_rate_raw` (the preset's 14 bit value, set by `apply_fx_chain`); without
///   it, or in tempo sync, the engine time law is used. The firmware cross-fades two taps for
///   45 ms when the value changes; the engine keeps its own slew.
/// * `reverb_mix`: the reverb send and dry gains follow `kRvbAmt` (`fw_map::reverb_send` / `reverb_dry`,
///   equal power; words VERIFIED on all 128 values, role EMPIRICAL). Only the mix: the engine's
///   reverb network keeps its own taps, decay and damping (the multi-tap routines are not ported).
/// * `reverb`: the Spring reverbs (`kRvbType` 0 and 1, `ReverbModel::Spring` and its variation)
///   run the firmware routine `0x12417E` with the ported core `0x123F61` ([`super::FwReverb`],
///   bit exact against the `sharc-fx` oracle, `tests_fw_rvb_golden.rs`) instead of the engine FDN.
///   The routine does the dry/wet mix itself (`kRvbAmt` words), so `reverb_mix` is not applied on
///   top. **Latency 4 frames** while it runs; the other reverb types keep the engine FDN (their
///   routines are not ported). Default off: see `docs/research/fx-reverb-leslie.md` s10 for the
///   comparison with the video.
/// * `compressor`: the layer compressor is the firmware gain computer ([`super::FwCompressor`])
///   with the `kCmpAmt` words. Algorithm VERIFIED, `kCmpAmt` words VERIFIED, slope and log gain
///   ASSUMED. **Latency 4 frames (83 us at 48 kHz)** on that layer; the stage runs even when
///   `comp_enabled` is false (amount 0, unity) so every layer of the mix keeps the same latency.
///
/// * `amp`: the Twin, Twin II, JC, JC II, Small and Small II amps run the firmware drive stage
///   ([`super::FwAmpDrive`] with the real tables and the words of `kAmpTypeNew`, `kAmpDrive` =
///   `127 * drive / 10`) instead of the engine's `tanh` drive and RBJ cabinet voicing. Words,
///   tables and algorithm VERIFIED against the oracle (`tests_amp_golden.rs`); **latency 4 frames**
///   on that layer. The firmware's cabinet FIR and the organ unit's tone routines are not
///   modelled, so the engine's 3-band EQ still follows; To Rotary, LP24 and HP24 keep the engine
///   path (their type switch sends no drive stage words).
///
/// * `mod1`: the Mod 1 types A-PAN (`kFx1Type` 0, 1) and TREM (2, 3) run the firmware routines
///   `0x122D93` ([`super::FwAutoPan`]) and `0x122C39` ([`super::FwAllpass`] at mix 0) with the
///   instance words of the FX image and the `kFx1Amt` / `kFx1RateClkDiv` words
///   (`fw_mod1`; `docs/research/fx-mod-types.md`). Routines VERIFIED against the oracle, words
///   VERIFIED, the TREM role EMPIRICAL. The LFO runs at the firmware frame rate (Hz equal), the
///   rate scale is 0.03 .. 5.3 Hz. **Latency 4 frames** on that layer. Free running only
///   (Master Clock sync keeps the engine path); RM, A-WAH, WAH and PUMP keep the engine models.
///
/// * `eq`: the Amp EQ (`kAmpBass`, `kAmpMid`, `kAmpMidFreq`, `kAmpTreble`) runs the ported tone
///   stack `0x1243F4` ([`super::FwToneStack2`]) with the ARM's words (`fw_eq`,
///   `docs/research/fx-eq-words.md`) instead of the engine's three biquads. Routine and words
///   VERIFIED; the joint mid words, the interpolation between captured indices and the
///   organ unit's routine layout are ASSUMED; the recurrence runs at the engine rate (the
///   firmware's is 43,402 Hz, so frequencies are 1.106 times higher at 48 kHz). **Latency 2
///   frames** on that layer. `kCmpResponse` reaches the compressor only with
///   `compressor_response` (D362).
/// * `delay_fb_filter` (default since D1152), `delay_ping_pong` (opt-in, D486): the `kDlyFbkFilt` all-pass pair
///   and the `kDlyFbkPingPong` send matrix (`docs/research/fx-delay-feedback-words.md`). Words
///   VERIFIED against the ARM, kernels against the `sharc-fx` oracle.
///
/// Not switchable yet, because the audio path needs words or tables that are not decoded: the
/// delay line itself (`FwDelay` / the ring variant `0x120AB5`: ring length, waveshaper and damping
/// words) and the delay feedback effects. The 4-frame tone stack `FwToneStack4` is not wired: the
/// organ unit installs the 2-frame stack (`org-system-load-pno1.script` writes `0x1250CF`, never
/// `0x125172`), which `eq` already runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareFx {
    /// Delay mix law of `kDlyMix`.
    pub delay_laws: bool,
    /// Firmware compressor with the `kCmpAmt` words.
    pub compressor: bool,
    /// Firmware delay time law of `kDlyRateClkDiv` (free-running delay only).
    pub delay_time: bool,
    /// Reverb mix law of `kRvbAmt`.
    pub reverb_mix: bool,
    /// Firmware reverb routine for the Spring types (`kRvbType` 0, 1); other types use the FDN.
    pub reverb: bool,
    /// Firmware Amp drive stage with the `kAmpTypeNew` words (Twin, JC, Small families).
    pub amp: bool,
    /// Opt-in: the synth layers run the synth units' own amp cabinet (routine `0x122B1D` at twice
    /// the DSP frame rate, [`super::fw_synth_cab`]) instead of the organ and piano one; about 6 dB
    /// louder. The words come from the user's OS update file (`NS4_WAVE_TABLES`, D128); without it
    /// the switch changes nothing. Only read with `amp`. VERIFIED against the oracle
    /// (`docs/research/fx-synth-cabinet.md`). Not in `FX_PORT_NAMES`, not in `ALL`.
    pub synth_cab: bool,
    /// Firmware A-PAN (Fx1 types 0, 1) and TREM (types 2, 3) with the `kFx1Amt` /
    /// `kFx1RateClkDiv` words.
    pub mod1: bool,
    /// Firmware PUMP (Fx1 types 10, 11, `0x122D2C`), on by default (D134): follows the Master
    /// Clock when the program syncs to it (counter tick plus one cycle per division), free runs
    /// otherwise. `false` (`--legacy-pump`) restores the engine pump model (`fx/mod1_dynamic.rs`).
    /// Not in `FX_PORT_NAMES`: like `amp` it has its own opt-out. Independent of `mod1`.
    pub pump: bool,
    /// Firmware Amp EQ (tone stack `0x1243F4` with the `kAmpTreble` / `kAmpBass` / `kAmpMid` /
    /// `kAmpMidFreq` words) in place of the engine's three biquads.
    pub eq: bool,
    /// Firmware Mod 2 (`kFx2Type` 0 to 11: `PHAS`, `FLANG`, `CHOR`, `VIBE`, `ENS`, `SPIN`) with the
    /// `kFx2Amt` / `kFx2Rate` words. `ENS` runs with ASSUMED circular tap registers (D95).
    pub mod2: bool,
    /// Firmware Amp `LP24` / `HP24` (state variable pair `0x124EFA`, `kAmpMidFreq` / `kAmpMid`
    /// words) in place of the engine's two biquad pairs. On in [`Self::ALL`] and [`Self::PARITY`]
    /// since D325 (owner approval, 2026-12-18; `--legacy-lp24` and `--legacy-fx-ports` turn it
    /// off). Not in [`FX_PORT_NAMES`](super::FX_PORT_NAMES): it has its own opt-out. No hardware
    /// clip confirms it (`docs/research/amp-types-789.md`); routine, words and mappings VERIFIED.
    /// Latency 4 frames on an LP24 / HP24 layer.
    pub lp24: bool,
    /// Default since D187: the compressor context carries the firmware's own gain-law words (SLOPE 0.75
    /// / 1.0, REDUCTION_SCALE 1/96, TABLE1 2^-16, LOG_GAIN 6.0, read from the FX image row and not
    /// written by the ARM or the routine) instead of the ASSUMED ones (`fw_params::CMP_SLOPE`).
    /// Only read with `compressor`. Not in `FX_PORT_NAMES`: it is a refinement of the `compressor`
    /// port, on in `ALL` and `PARITY`; `--legacy-compressor-row` and `--legacy-fx-ports` turn it off.
    pub compressor_row: bool,
    /// Opt-in (D186): the firmware RM / A-WAH / WAH / PUMP stage runs the frames per call of the
    /// layer's unit (`LayerFxChain::mod1_unit_frames`: 2 for the organ and piano units, 4 for the
    /// synth units, the ARM's block count words times two frames) instead of
    /// `LayerFxChain::mod1_rest_frames`. Only read with `mod1`. Not in `FX_PORT_NAMES`, not in `ALL`.
    pub mod1_unit_calls: bool,
    /// Opt-in: the Amp EQ runs the tone stack routine of the layer's unit, `0x124497` (4 frames per
    /// call) on the synth chains and `0x1243F4` elsewhere (`LayerFxChain::mod1_unit_frames`),
    /// instead of `LayerFxChain::eq_frames`. VERIFIED install rows (`tools/fx_tone_rows.py`). The
    /// words stay the piano's. Only read with `eq`. Not in `FX_PORT_NAMES`, not in `ALL`.
    pub eq_unit_calls: bool,
    /// Opt-in: the Amp EQ words come from the ARM's laws (`fw_eq_words`) instead of the 13-point
    /// tables and the product form of mid gain and mid frequency. VERIFIED against a full ARM
    /// capture (`tools/fx_eq_law.py`). Only read with `eq`. Not in `FX_PORT_NAMES`, not in `ALL`.
    pub eq_word_laws: bool,
    /// Opt-in (D214): the firmware compressor runs ahead of the amp / LP24 stage instead of after
    /// the EQ. The block-rate gain steps of the gain computer then meet the amp low-pass; after the
    /// amp they leave a broadband floor 15 to 17 dB above the hardware clip A:25 at 5 to 16 kHz
    /// (`docs/research/treble-excess-by-engine.md`). ASSUMED position. Only read with
    /// `compressor`. Not in `FX_PORT_NAMES`, not in `ALL`.
    pub compressor_first: bool,
    /// Verified Mod 1/2 law refinements across all 128 values and engine sample rates:
    /// SPIN `c[-17] = 0x21d2b` floor + phase/ramp scaling, ENS `c[6], c[7], c[10]` delay scaling,
    /// RM `c[-32]` 128-entry rate table, and A-WAH `c[-20] = (v / 256)^2` closed form.
    /// On in [`Self::ALL`] and [`Self::PARITY`] since D380 (owner approval 2026-12-21; opt-in D314,
    /// guard D367); `--legacy-mod-fx-laws`, `--legacy-fx-ports` and `--legacy-all` turn it off.
    /// Not in `FX_PORT_NAMES`: it has its own opt-out.
    pub mod_fx_laws: bool,
    /// Opt-in (D316): the PUMP Master Clock word follows the firmware law end to end: the ARM sends
    /// `R1 = round(bpm * 2^40 / (960 F))` to PNO core 1 `DM(0xB016E)`, the PNO routine adds `R1 / 256` to
    /// a 32 bit word every pass (two frames, `F / 2`), and nothing resets it (free run since the DSP
    /// start; the engine stage no longer restarts the word when the sync turns on or off). Only read
    /// with `pump`. Not in `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub pump_clock_law: bool,
    /// Opt-in (D362): `LayerFxChain::comp_fast` (`kCmpResponse`, 0 / 1) writes the compressor attack
    /// pair `c[-0x20]` and release pair `c[-0x1E]` the way the ARM does (word values of the Q16.16
    /// capture, `fx::fw_map::CMP_RESPONSE_*`). Without it the firmware compressor ignores the flag,
    /// which the old `cell_word` capture had shown (the cell is Q16.16 for this id). Only read with
    /// `compressor`. Not in `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub compressor_response: bool,
    /// Opt-in (D365): the CHOR variation (Mod 2 type 5) runs on 40-bit extended-precision registers
    /// (`fw_chorus5x`), which the firmware has and the f32 port lacks; null against the live
    /// oracle -90 dB (f32) to the value in `docs/research/fx-chor5-ext40.md`. Only read with
    /// `mod2`. Not in `FX_PORT_NAMES`, not in `ALL`, off by default: the 40-bit port costs about
    /// six times the CPU of the f32 one for a difference below -80 dB (D1152).
    pub chorus_ext40: bool,
    /// The delay line input runs the firmware high-pass / low-pass all-pass pair of `kDlyFbkFilt`
    /// (`fw_delay_fb`, words VERIFIED), in place of the engine's feedback filter. It runs for `Off`
    /// too (5 Hz and 7.5 kHz). On in [`Self::ALL`] and [`Self::PARITY`] (opt-in D485;
    /// `--legacy-delay-fb-filter`, `--legacy-fx-ports` and `--legacy-all` turn it off). Not in
    /// `FX_PORT_NAMES`.
    pub delay_fb_filter: bool,
    /// Opt-in: the corners of the firmware feedback filter at the sample rate of the delay unit,
    /// an octave above those of `delay_fb_filter` alone (`fw_delay_fb::design_rate`). Only where
    /// that filter runs. Not in `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub delay_fb_unit_rate: bool,
    /// Opt-in: what the firmware routine does to the samples it writes into the delay line
    /// (`fw_delay_line`): the level ratio that makes up for the feedback filter's loss (up to
    /// +3.5 dB) and packed 16-bit float storage. Implies the `delay_fb_filter` all-passes. Not in
    /// `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub delay_line: bool,
    /// Opt-in: the delay feedback effect `SPACE` as the stage the firmware installs after the delay,
    /// four all-passes per channel on the whole delay output (`fw_delay_space`), in place of the
    /// engine's effect on the repeats. Not on organ layers. Not in `FX_PORT_NAMES`, not in `ALL`,
    /// off by default.
    pub delay_fb_space: bool,
    /// Opt-in: the delay feedback effect `VIBE` as the stage the firmware installs after the delay,
    /// three swept all-passes per channel on the whole delay output (`fw_delay_vibe`), in place of
    /// the engine's effect on the repeats. Not on organ layers. Not in `FX_PORT_NAMES`, not in
    /// `ALL`, off by default.
    pub delay_fb_vibe: bool,
    /// The delay feedback effect `FLAM` as the firmware stage after the delay, on every chain:
    /// the first channel of the whole delay output comes back 41 ms (variation 83 ms) late
    /// (`fw_delay_flam`), in place of the engine's effect on the repeats. Off by default and not
    /// in `ALL` (hardware check open).
    pub delay_fb_flam: bool,
    /// Opt-in: what `kDlyMode` Analog does in the firmware (`fw_delay_analog`), in place of the
    /// engine's `tanh` and 80 ms slew: a soft asymmetric saturation of the line write, a low-pass
    /// on the wet output (cutoff per engine type) and a 75 ms time glide (the organ unit's; ASSUMED
    /// for the others). Implies the
    /// `delay_fb_filter` all-passes. No effect in Digital mode. Not in `FX_PORT_NAMES`, not in
    /// `ALL`, off by default.
    pub delay_analog_fw: bool,
    /// Opt-in (D486): a `kDlyFbkPingPong` delay uses the firmware send matrix (input to the left
    /// line, left to right at unity, right to left at the feedback; words VERIFIED). Not in
    /// `FX_PORT_NAMES`, not in `ALL`: the D22 guard scores it worse (D1152).
    pub delay_ping_pong: bool,
    /// Opt-in (D1084): the engine's tempo synced delay (no `kDlyRateClkDiv` value, so no firmware
    /// time) takes the three swing divisions from the ARM ratio table (`fw_delay_sync`) instead of
    /// the `8/7` placeholders of `DELAY_SYNC_BEATS`. Not in `FX_PORT_NAMES`, not in `ALL`.
    pub delay_swing: bool,
    /// Opt-in: a layer on amp type 7 `To Rotary` skips the engine tube drive. The firmware type
    /// switch installs no drive stage words for type 7 (VERIFIED, D148 / D195, `fw_amp_types`:
    /// `type_for(ToRotary) == None`); the engine drive adds +9.2 dB at drive 0.5 (D356). Whether
    /// the hardware drive knob does anything under type 7 is unconfirmed (ASSUMED). Not in
    /// `FX_PORT_NAMES`, not in `ALL`.
    pub to_rotary_no_drive: bool,
    /// With the amp off, `LP24` or `HP24` (organ layers: `To Rotary` too), the drive is the
    /// firmware routine `0x12500A` after the Amp EQ (`fw_clean_drive`, bit for bit at drive 0)
    /// instead of the engine's `tanh` ahead of it. Latency: one unit block (2 or 4 DSP frames),
    /// plus the converter's with the FX rate match, only while the drive is up.
    ///
    /// On by default since D1208 (owner decision 2026-12-22; `--legacy-clean-drive` restores the
    /// `tanh` drive). The input scale is EMPIRICAL (D1198). On in `ALL` and `PARITY`.
    pub clean_drive: bool,
    /// Opt-in: the firmware Amp EQ and compressor run once per DSP frame (43,402.34 Hz) behind
    /// their own rate converter, like the amp and reverb stages, so the tone stack's response in
    /// Hz and the compressor's attack and release are the firmware's (`fx/amp_tone.rs`). Adds
    /// about 0.8 ms of latency per layer. Needs the FX rate match; only read with `eq`,
    /// `compressor` or `clean_drive`. Not in `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub eq_comp_rate: bool,
    /// Opt-in: the Morph depth of `kFx1RateClkDiv` reaches the firmware Mod 1 stages, with the
    /// per type fraction law of `fx::mod1_rate_morph` (VERIFIED ARM run). Without it the stages
    /// keep the stored rate word and only the engine models follow the wheel. Only read with
    /// `mod1` or `pump`. Not in `FX_PORT_NAMES`, not in `ALL`.
    pub mod1_rate_morph: bool,
    /// Opt-in: the firmware Spring reverb (`reverb`, `kRvbType` 0, 1) runs the output filter words
    /// of `kRvbColor` Dark / Bright (`fw_rvb_words.rs`) instead of Normal for every colour. Not in
    /// `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub spring_color: bool,
    /// Opt-in: an A-PAN or TREM program with MST CLK follows the Master Clock in its firmware
    /// routine (`fx/mod1_clock.rs`) instead of running free at the stored rate. Without `mod1` the
    /// engine's auto-pan and tremolo take the tempo too.
    /// Not in `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub mod1_clock: bool,
    /// Opt-in: the A-Pan, Tremolo and Mod 2 routines run one call per 2 frames, the firmware's
    /// rate (`docs/research/fx-mod-call-rate.md`), in place of one per 4. Their LFOs and per call
    /// smoothers then run twice as fast, and the stage latency is 2 frames. Not in
    /// `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub mod_call_rate: bool,
    /// Delay feedback effect `CHOR` as installed by the firmware: the Mod 2 chorus on the whole
    /// delay output (dry included) instead of the engine's effect on the repeats
    /// (`fx/fw_delay_chorus.rs`). Off by default and in `ALL`: no hardware recording yet.
    pub delay_fb_chorus: bool,
    /// Opt-in: the multi-tap reverb (`reverb`, `kRvbType` 2..11) wraps its delay line index as a
    /// SHARC+ does (`ReverbMulti::set_signed_bounds`,
    /// `docs/research/fx-rvbmulti-bounds.md`). Changes the echo pattern audibly. Not in
    /// `FX_PORT_NAMES`, not in `ALL`, off by default.
    pub reverb_sharc_bounds: bool,
}

impl Default for FirmwareFx {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl FirmwareFx {
    /// The engine default: [`Self::ALL`], every firmware FX port including the two reverb ports
    /// since D410 (owner decision 2026-12-21: the native reverb follows the firmware;
    /// `--legacy-reverb` restores the D173 default [`Self::PARITY`], `--legacy-fx-ports` restores
    /// [`Self::PRE_PARITY`], `--legacy-mod2` also turns Mod 2 off). Mod 2 has been on since D163
    /// and the amp earlier; D173 added the delay laws and time, the compressor, Mod 1 and the EQ
    /// after the owner's approval of 2026-11-20 (`docs/research/program-ranking-fx.md` s7).
    pub const DEFAULT: Self = Self::ALL;

    /// The default of D163 to D170: the amp and Mod 2. What `--legacy-fx-ports` restores.
    pub const PRE_PARITY: Self = Self {
        amp: true,
        pump: true,
        mod2: true,
        ..Self::OFF
    };

    /// The default before D163 (`amp` and `pump`), what `--legacy-all` and `--legacy-mod2` restore.
    pub const LEGACY: Self = Self {
        amp: true,
        pump: true,
        ..Self::OFF
    };

    /// Every switch off.
    pub const OFF: Self = Self {
        delay_laws: false,
        compressor: false,
        delay_time: false,
        reverb_mix: false,
        reverb: false,
        amp: false,
        mod1: false,
        pump: false,
        eq: false,
        mod2: false,
        lp24: false,
        compressor_row: false,
        mod1_unit_calls: false,
        eq_unit_calls: false,
        eq_word_laws: false,
        compressor_first: false,
        mod_fx_laws: false,
        pump_clock_law: false,
        compressor_response: false,
        chorus_ext40: false,
        delay_fb_filter: false,
        delay_line: false,
        delay_fb_space: false,
        delay_fb_vibe: false,
        delay_fb_flam: false,
        delay_fb_unit_rate: false,
        delay_analog_fw: false,
        delay_ping_pong: false,
        delay_swing: false,
        to_rotary_no_drive: false,
        clean_drive: false,
        spring_color: false,
        eq_comp_rate: false,
        mod1_rate_morph: false,
        mod1_clock: false,
        mod_call_rate: false,
        delay_fb_chorus: false,
        reverb_sharc_bounds: false,
        synth_cab: false,
    };

    /// Every firmware port except the two reverb ports: delay laws and time, compressor, Mod 1,
    /// EQ, Mod 2 and the amp. The default from D173 to D356 (reverb flipped by D410); what
    /// `--legacy-reverb` restores (`--firmware-fx-ports parity` names it).
    ///
    /// EMPIRICAL: the set `docs/research/program-ranking-fx.md` found to explain the ranked
    /// distance of the worst 20 programs (mean score 18.14 to 2.19 with this set switched on,
    /// against 0 for `ALL`); the reverb ports are left out because the owner hears the firmware
    /// reverb worse than the engine reverb on A:21 (`docs/research/firmware-flag-audit.md`).
    pub const PARITY: Self = Self {
        reverb_mix: false,
        reverb: false,
        ..Self::ALL
    };

    /// Every switch on.
    pub const ALL: Self = Self {
        delay_laws: true,
        compressor: true,
        delay_time: true,
        reverb_mix: true,
        reverb: true,
        amp: true,
        mod1: true,
        pump: true,
        eq: true,
        mod2: true,
        lp24: true,
        compressor_row: true,
        mod1_unit_calls: false,
        eq_unit_calls: false,
        eq_word_laws: false,
        compressor_first: false,
        mod_fx_laws: true,
        pump_clock_law: false,
        compressor_response: false,
        chorus_ext40: false,
        delay_fb_filter: true,
        delay_line: false,
        delay_fb_space: false,
        delay_fb_vibe: false,
        delay_fb_flam: false,
        delay_fb_unit_rate: false,
        delay_analog_fw: false,
        delay_ping_pong: false,
        delay_swing: false,
        to_rotary_no_drive: false,
        clean_drive: true,
        spring_color: false,
        eq_comp_rate: false,
        mod1_rate_morph: false,
        mod1_clock: false,
        mod_call_rate: false,
        delay_fb_chorus: false,
        reverb_sharc_bounds: false,
        synth_cab: false,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_pump() -> bool {
        std::hint::black_box(FirmwareFx::ALL).pump
    }

    #[test]
    fn default_is_off_and_all_turns_every_switch_on() {
        assert_eq!(FirmwareFx::default(), FirmwareFx::DEFAULT);
        let d = std::hint::black_box(FirmwareFx::DEFAULT);
        assert!(
            d.amp && d.pump && d.delay_laws && d.compressor,
            "PARITY is the default (D173)"
        );
        assert!(
            !FirmwareFx::OFF.pump && all_pump(),
            "PUMP is on by default (D134)"
        );
        assert!(d.mod2, "the firmware Mod 2 is the default since D163");
        let pre = std::hint::black_box(FirmwareFx::PRE_PARITY);
        assert!(pre.amp && pre.mod2 && !pre.delay_laws && !pre.compressor && !pre.eq && !pre.mod1);
        let legacy = std::hint::black_box(FirmwareFx::LEGACY);
        assert!(!legacy.mod2 && legacy.amp && legacy.pump);
        let all = std::hint::black_box(FirmwareFx::ALL);
        assert!(
            all.delay_laws
                && all.compressor
                && all.delay_time
                && all.reverb_mix
                && all.reverb
                && all.amp
                && all.mod1
                && all.eq
                && all.mod2
        );
        assert!(d.reverb && d.reverb_mix, "the firmware reverb is on (D410)");
        assert!(
            !std::hint::black_box(FirmwareFx::PARITY).reverb,
            "PARITY is the D173 default"
        );
        assert!(
            d.mod1 && all.mod1,
            "the firmware Mod 1 is on by default since D173"
        );
        assert!(all.mod2, "the firmware Mod 2 is part of ALL");
        assert!(
            d.eq && all.eq,
            "the firmware EQ is on by default since D173"
        );
        assert_ne!(all, FirmwareFx::OFF);
    }

    #[test]
    fn parity_is_all_without_the_reverb_ports_and_all_is_the_default() {
        let p = std::hint::black_box(FirmwareFx::PARITY);
        assert!(p.delay_laws && p.delay_time && p.compressor && p.mod1 && p.eq && p.mod2 && p.amp);
        assert!(!p.reverb && !p.reverb_mix);
        assert_eq!(FirmwareFx::ALL, FirmwareFx::DEFAULT, "D410");
        assert_ne!(p, FirmwareFx::DEFAULT);
        assert_ne!(p, FirmwareFx::ALL);
        assert_ne!(p, FirmwareFx::PRE_PARITY);
    }
}
