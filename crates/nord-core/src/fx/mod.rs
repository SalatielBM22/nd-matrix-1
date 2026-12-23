//! 7 Independent Per-Layer FX Chains (`Mod1`, `Mod2`, `Amp/EQ`, `Delay`, `Reverb`) & Master Bus.
//!
//! Spec: `docs/specs/effects-and-routing.md`

use crate::morph::{MorphControllers, MorphParameter};
use std::f32::consts::TAU;

mod amp_eq;
mod amp_tone;
mod biquad;
mod bypass;
mod canon_rate;
mod delay;
mod firmware_fx;
mod firmware_fx_ports;
mod fw_allpass;
mod fw_amp_drive;
mod fw_amp_stage;
mod fw_amp_types;
mod fw_autopan;
mod fw_awah;
mod fw_cabinet;
mod fw_cabinet_simd;
mod fw_cabinet_taps;
mod fw_chorus;
mod fw_chorus4;
mod fw_chorus5;
mod fw_chorus5x;
mod fw_clean_drive;
mod fw_clean_drive_stage;
mod fw_coeffs;
mod fw_compressor;
mod fw_defaults;
mod fw_defaults_table;
mod fw_delay;
mod fw_delay_analog;
mod fw_delay_chorus;
mod fw_delay_fb;
mod fw_delay_flam;
pub(crate) use fw_delay_analog::DelayUnit;
mod fw_call;
mod fw_delay_line;
mod fw_delay_space;
mod fw_delay_stages;
pub mod fw_delay_sync;
mod fw_delay_table;
pub mod fw_delay_time;
mod fw_delay_vibe;
mod fw_drive_tables;
mod fw_ens;
mod fw_eq;
mod fw_eq_stack;
mod fw_eq_tables;
mod fw_eq_words;
mod fw_ext40;
mod fw_flang;
pub mod fw_leslie;
mod fw_leslie_callee;
mod fw_leslie_core;
mod fw_leslie_data_a;
mod fw_leslie_data_b;
mod fw_leslie_data_c;
mod fw_leslie_main_a;
mod fw_leslie_main_b;
mod fw_leslie_main_c;
mod fw_leslie_main_d;
mod fw_leslie_main_e;
mod fw_leslie_ops;
mod fw_leslie_pages;
mod fw_leslie_ring;
pub mod fw_leslie_tail;
mod fw_leslie_typed_a;
mod fw_leslie_typed_b;
mod fw_leslie_typed_c;
mod fw_leslie_typed_callee;
mod fw_leslie_typed_d;
mod fw_leslie_typed_e;
mod fw_live;
mod fw_lp24;
mod fw_lp24_tables;
pub mod fw_map;
mod fw_mod1;
mod fw_mod1_data;
mod fw_mod1_dense;
mod fw_mod1_rest;
mod fw_mod2;
mod fw_mod2_data;
mod fw_mod2_dense;
mod fw_mod2_law_stage;
mod fw_mod2_run;
mod fw_mod2_tables;
mod fw_params;
mod fw_pe;
mod fw_pe40;
mod fw_pe_ops;
mod fw_phas0;
mod fw_phas1;
mod fw_pump;
mod fw_pump_clock;
mod fw_rate_match;
mod idle_skip;
mod rate_fir;
pub(crate) use fw_pump_clock::sync_beats as pump_sync_beats;
mod fw_reverb;
mod fw_rm;
mod fw_rvb_core;
mod fw_rvb_steps;
mod fw_rvb_words;
mod fw_rvb_wrap;
mod fw_rvbm;
mod fw_rvbm_colors;
mod fw_rvbm_flat;
mod fw_rvbm_ops;
mod fw_rvbm_steps_core;
#[cfg(test)]
mod fw_rvbm_steps_wrap;
mod fw_rvbm_words;
pub(crate) mod fw_short_float;
mod fw_spin;
mod fw_stage;
pub(crate) mod fw_synth_cab;
mod fw_synth_cab_data;
mod fw_tone_stack;
mod fw_vibe;
mod fw_vibe_stage;
mod fw_wah;
mod fw_words;
mod master;
mod master_iir;
mod mod1_clock;
mod mod1_dynamic;
mod mod1_rate;
mod mod1_rate_morph;
mod mod2_spin;
mod modulation;
mod reverb;
mod reverb_variation;
mod sharing;
#[cfg(test)]
mod support;
mod tables;
#[cfg(test)]
mod tests_allpass_golden;
#[cfg(test)]
mod tests_amp_golden;
#[cfg(test)]
mod tests_apan_golden;
#[cfg(test)]
mod tests_biquad_golden;
#[cfg(test)]
mod tests_bypass;
#[cfg(test)]
mod tests_cabinet_golden;
#[cfg(test)]
mod tests_canon_rate;
#[cfg(test)]
mod tests_chain;
#[cfg(test)]
mod tests_chorus_golden;
#[cfg(test)]
mod tests_compressor_golden;
#[cfg(test)]
mod tests_delay;
#[cfg(test)]
mod tests_delay_golden;
#[cfg(test)]
mod tests_firmware_fx;
#[cfg(test)]
mod tests_fw_amp_chain;
#[cfg(test)]
mod tests_fw_clean_drive_golden;
#[cfg(test)]
mod tests_fw_comp_first;
#[cfg(test)]
mod tests_fw_delay_morph;
#[cfg(test)]
mod tests_fw_delay_time;
#[cfg(test)]
mod tests_fw_eq_chain;
#[cfg(test)]
mod tests_fw_eq_memo;
#[cfg(test)]
mod tests_fw_leslie_data;
#[cfg(test)]
mod tests_fw_leslie_golden;
#[cfg(test)]
mod tests_fw_leslie_golden_data;
#[cfg(test)]
mod tests_fw_leslie_native;
#[cfg(test)]
mod tests_fw_leslie_speed;
#[cfg(test)]
mod tests_fw_leslie_tail;
#[cfg(test)]
mod tests_fw_lp24_calls;
#[cfg(test)]
mod tests_fw_lp24_calls_data;
#[cfg(test)]
mod tests_fw_lp24_chain;
#[cfg(test)]
mod tests_fw_lp24_golden;
#[cfg(test)]
mod tests_fw_lp24_mapping;
#[cfg(test)]
mod tests_fw_lp24_rate;
#[cfg(test)]
mod tests_fw_lp24_sweep;
#[cfg(test)]
mod tests_fw_map;
#[cfg(test)]
mod tests_fw_mod1_chain;
#[cfg(test)]
mod tests_fw_mod1_unit_calls;
#[cfg(test)]
mod tests_fw_mod2_chain;
#[cfg(test)]
mod tests_fw_pump_sync;
#[cfg(test)]
mod tests_fw_rate_match_chain;
#[cfg(test)]
mod tests_fw_reverb_chain;
#[cfg(test)]
mod tests_fw_reverb_mix;
#[cfg(test)]
mod tests_fw_reverb_pinned;
#[cfg(test)]
mod tests_fw_reverb_rate;
#[cfg(test)]
mod tests_fw_rvb_golden;
#[cfg(test)]
mod tests_fw_rvb_golden_data;
#[cfg(test)]
mod tests_fw_rvbm_color;
#[cfg(test)]
mod tests_fw_rvbm_floor;
#[cfg(test)]
mod tests_fw_rvbm_golden;
#[cfg(test)]
mod tests_fw_rvbm_golden_data;
#[cfg(test)]
mod tests_fw_rvbm_levels;
#[cfg(test)]
mod tests_fw_rvbm_long;
#[cfg(test)]
mod tests_fw_rvbm_long_data;
#[cfg(test)]
mod tests_fw_rvbm_signed;
#[cfg(test)]
mod tests_fw_rvbm_tail;
#[cfg(test)]
mod tests_fw_series;
#[cfg(test)]
mod tests_lfo_golden;
#[cfg(test)]
mod tests_master_golden;
#[cfg(test)]
mod tests_mod1_clock_golden;
#[cfg(test)]
mod tests_mod1_golden;
#[cfg(test)]
mod tests_mod2_dense_golden;
#[cfg(test)]
mod tests_mod2_golden;
#[cfg(test)]
mod tests_mod2_hw_delay;
#[cfg(test)]
mod tests_mod_call_rate;
#[cfg(test)]
mod tests_mod_fx_laws_default;
#[cfg(test)]
mod tests_reserve_stages;
#[cfg(test)]
mod tests_resonant_golden;
#[cfg(test)]
mod tests_rvb_wrap_golden;
#[cfg(test)]
mod tests_wired_words;
#[cfg(test)]
mod tests_wired_words_chain;
#[cfg(test)]
mod tests_wired_words_default;
#[cfg(test)]
mod tests_wired_words_golden;
mod types;

pub use biquad::*;
pub use canon_rate::{CanonRate, CANON_RATE_HZ};
pub use firmware_fx::FirmwareFx;
pub use firmware_fx_ports::PORT_NAMES as FX_PORT_NAMES;
pub use fw_allpass::{ctx as fw_allpass_ctx, FwAllpass};
pub use fw_amp_drive::{ctx as fw_amp_drive_ctx, DriveTables, FwAmpDrive};
pub use fw_autopan::{ctx as fw_autopan_ctx, FwAutoPan};
pub use fw_compressor::{ctx as fw_compressor_ctx, FwCompressor};
pub use fw_delay::{ctx as fw_delay_ctx, DelayIo, FwDelay};
pub use fw_ext40::{Fp, E40};
pub use fw_leslie::{FwLeslie, FwLeslieE40};
pub use fw_leslie_ring::RingAdvance;
pub use fw_live::{live_install, live_install_eq, LiveInstall};
pub use fw_map::AllpassType;
pub use fw_params::{
    compressor_for_amount, compressor_for_amount_row, set_allpass, set_amp_drive,
    set_compressor_amount, set_delay, set_tone_stack, CMP_SLOPE,
};
pub use fw_pump_clock::arm_increment as pno_tempo_word;
pub use fw_rate_match::RateMatch;
pub use fw_reverb::{FwReverb, FwReverbF32};
pub use fw_rvb_wrap::{mix2 as fw_rvb_mix2, FwRvbWrap};
pub use fw_rvbm::{FwReverbMulti, FwReverbMultiF32};
pub use fw_tone_stack::{ctx as fw_tone_stack_ctx, FwToneStack2, FwToneStack4};
pub use master::MasterBus;
pub use mod1_rate::{
    mod1_rate_after_type_change, mod1_rate_hz_of_norm, mod1_rate_norm_of_hz, mod1_rate_range,
    MOD1_LFO_RATE_RANGE_HZ, RING_MOD_CARRIER_RANGE_HZ,
};
pub use tables::*;
pub use types::*;

/// Fixed stereo delay line capacity (131,072 samples ≈ 2.73 s at 48 kHz; zero heap allocations during `process`).
const DELAY_LINE_LEN: usize = 131_072;

/// Fixed stereo modulation buffer capacity for Chorus / Vibe / Flanger (2048 samples ≈ 42 ms at 48 kHz).
const MOD2_LINE_LEN: usize = 2048;

/// Number of delay lines in the stereo Feedback Delay Network (FDN) Reverb.
const FDN_SIZE: usize = 4;

/// Fixed FDN circular buffer capacity (8192 samples ≈ 170 ms at 48 kHz; zero runtime allocs).
const FDN_BUF_LEN: usize = 8192;

/// Base prime sample delay lengths for the 4 FDN delay lines (calibrated for Room @ 48 kHz).
const FDN_DELAYS: [usize; FDN_SIZE] = [1399, 1747, 2113, 2551];

/// Prime stereo input-diffuser allpass lengths (`[L0, L1, R0, R1]`) to eliminate metallic slapback.
const REV_AP_DELAYS: [usize; FDN_SIZE] = [149, 331, 179, 389];

/// Reads a linearly interpolated delayed sample from a circular buffer.
#[inline]
fn read_ring_interpolated(buf: &[f32], write_idx: usize, delay_samples: f32) -> f32 {
    let cap = buf.len();
    let d = delay_samples.clamp(1.0, (cap - 2) as f32);
    let read_pos = (write_idx as f32 - d).rem_euclid(cap as f32);
    let idx0 = (read_pos as usize) % cap;
    let idx1 = (idx0 + 1) % cap;
    let frac = read_pos - read_pos.floor();
    buf[idx0] + frac * (buf[idx1] - buf[idx0])
}

#[inline]
fn morph_active(p: &MorphParameter) -> bool {
    p.delta_wheel.abs() > 1e-5 || p.delta_pedal.abs() > 1e-5 || p.delta_aftertouch.abs() > 1e-5
}

/// Dedicated 5-slot stereo FX pipeline instantiated independently inside each of the 7 layers.
#[derive(Debug, Clone)]
pub struct LayerFxChain {
    /// Rate the chain runs at: the host rate, or [`CANON_RATE_HZ`] when `canon` converts (D329).
    pub sample_rate: f32,
    /// Converter between the host rate and [`CANON_RATE_HZ`]; `None` at 48 kHz or an unsupported host rate.
    canon: Option<Box<CanonRate>>,
    pub mod1_type: Mod1Type,
    pub mod1_rate_hz: f32,
    pub mod1_amount: f32,
    /// Mod 1 VARIATION (manual p.49): harder pan / square tremolo / stereo ring mod. Default off.
    pub mod1_variation: bool,
    /// Mod 1 PED mode (manual p.49, Wah): the filter position follows `mod1_ped_pos` instead of the LFO.
    pub mod1_ped: bool,
    /// Wah PED position `0..=1` (pedal / Rate knob; ASSUMED 0.5 centre default).
    pub mod1_ped_pos: f32,
    /// Master Clock sync of the Mod 1 rate (A-Pan / Trem / Wah / Pump, manual p.50): beats per cycle; `Some` overrides
    /// `mod1_rate_hz` with `bpm / 60 / beats` Hz. Not used by Ring Mod (pitch). Default `None`.
    pub mod1_sync_beats: Option<f32>,
    /// MST CLK division of the loaded A-PAN / TREM program, used by `FirmwareFx::mod1_clock`.
    mod1_program_beats: Option<f32>,
    pub mod2_type: Mod2Type,
    pub mod2_rate_hz: f32,
    pub mod2_amount: f32,
    /// Mod 2 VARIATION (manual p.50): vintage chorus, mono flanger / vibe, Bi-Phase phaser. Default off.
    pub mod2_variation: bool,
    pub amp_cabinet: AmpCabinet,
    /// `Type II` / `Very Small Speaker` variation flag. It selects the II amp type of the firmware stage
    /// (`fw_amp_types::type_for`, VERIFIED words per type, `tests_amp_golden.rs`).
    pub amp_variation: bool,
    /// Use the firmware biquad sets of the ARM Amp type switch where a mode is mapped to one
    /// (`fw_coeffs::amp_fw_case_for`, ASSUMED: `Small Speaker` only). Default `false`: RBJ voicing.
    pub amp_fw_coeffs: bool,
    /// Resonance (`0.0..=10.0`) of the `LP24` / `HP24` modes (replaces the Mid gain knob).
    pub eq_filter_res: f32,
    pub drive_amount: f32,
    pub eq_bass_db: f32,
    pub eq_mid_db: f32,
    pub eq_mid_freq_hz: f32,
    /// Exact `kAmpMidFreq` index `0..=127` of the program (or morph) that set `eq_mid_freq_hz`. The Hz
    /// table repeats display values (`EQ_FREQ_HZ[65] == [66]`), so Hz alone loses up to one step; the
    /// `LP24` / `HP24` port uses the hint while `EQ_FREQ_HZ[hint] == eq_mid_freq_hz` (D234).
    pub eq_mid_freq_index: Option<u8>,
    pub eq_treble_db: f32,
    pub comp_enabled: bool,
    pub comp_amount: f32,
    pub comp_fast: bool,
    pub delay_enabled: bool,
    pub delay_time_ms: f32,
    pub delay_clock_sync: bool,
    pub delay_subdivision: DelaySubdivision,
    /// Hardware master-clock fraction in beats; overrides `delay_subdivision` when `Some`.
    pub delay_sync_beats: Option<f32>,
    pub delay_analog: bool,
    pub delay_ping_pong: bool,
    pub delay_filter: DelayFilterMode,
    pub delay_fx: DelayFeedbackFx,
    /// Variation of the feedback effect (mono Ensemble/Vibe, wide Chorus, 40 ms Flam, 100 % wet Space).
    pub delay_fx_variation: bool,
    pub delay_feedback: f32,
    /// `kDlyFbkAmt` of the program or morph before the 0.95 ceiling of `delay_feedback`, for the
    /// feedback effect stage (`fw_delay_chorus`), whose settings come from the knob.
    pub(crate) delay_feedback_knob: f32,
    pub delay_mix: f32,
    pub reverb_model: ReverbModel,
    pub reverb_color: ReverbColor,
    pub reverb_mix: f32,
    /// True once `apply_fx_chain` wrote a program's FX block into this chain; the firmware
    /// defaults (`apply_firmware_defaults`) then leave it alone (bean ns4-3o4j).
    pub program_loaded: bool,
    /// Reverb VARIATION of Spring (longer tail; also picks firmware reverb type 1) and Booth / Room
    /// (longer pre-delay), manual p.52-53;
    /// the right-hand types use `ReverbColor::Chorale`. Default off (bit-identical to before).
    pub reverb_variation: bool,
    /// Opt-in firmware pre-delay durations for Booth / Room VARIATION (default `false`, D22/D136,
    /// D355). When `true`, replaces the `ASSUMED` 35 ms `PREDELAY_VARIATION_SEC` with the
    /// `VERIFIED` `0x9438d` delta words (`fw_rvbm_words.rs`, measured on `FwReverbMulti` oracle:
    /// Booth +88.6 ms / Room +124.7 ms at 48 kHz = +97.99 / +137.91 ms at 43,402.34 Hz).
    /// Note: `PREDELAY_LEN` (8192) clamps Room's 137.9 ms above ~59.4 kHz (96 kHz needs 13,236).
    pub fw_reverb_predelay: bool,
    /// Skips this chain's reverb (the engine sets it while Reverb GLOBAL mode is active, manual p.52).
    pub bypass_reverb: bool,
    /// Rack bypass (`FX on` off): the dry input passes after a 5 ms fade and the effect state is
    /// left untouched, so switching back resumes the rack as it was. Default `false` (bit-identical).
    pub bypass: bool,
    pub morph: FxMorphSet,
    /// Firmware stages of the chain (`FirmwareFx::DEFAULT`: amp and Mod 2; the delay, compressor,
    /// reverb, Mod 1 and EQ ports are opt-in). Mod 2 runs only for chains with the raw words.
    pub firmware_fx: FirmwareFx,
    /// 14 bit `kDlyRateClkDiv` value (`0..=16383`) of the program; read only with
    /// `firmware_fx.delay_time` (the engine sets it from the preset). `None`: engine time.
    pub delay_rate_raw: Option<u16>,
    /// 7 bit `kFx1RateClkDiv` value (`0..=127`) of the program; read only with `firmware_fx.mod1`
    /// (the engine sets it from the preset). `None`: engine rate.
    pub mod1_rate_raw: Option<u8>,
    /// Fraction of a step above `mod1_rate_raw` (`0..1`), non zero only under a Morph with
    /// `FirmwareFx::mod1_rate_morph`.
    pub mod1_rate_frac: f32,
    /// Raw `kFx1Type` (`0..=11`) of the program; the firmware Mod 1 runs for 0..=3 only (the
    /// engine's `Mod1Type` folds the Pump types 10, 11 into `Tremolo`). `None`: engine path.
    pub mod1_type_raw: Option<u8>,
    /// 7 bit `kFx2RateClkDiv` value (`0..=127`) of the program; read only with `firmware_fx.mod2`.
    pub mod2_rate_raw: Option<u8>,
    /// Raw `kFx2Type` (`0..=11`) of the program; the firmware Mod 2 runs for every type 0 to 11.
    pub mod2_type_raw: Option<u8>,
    fw_mod1: Option<fw_mod1::FwMod1Stage>,
    /// The firmware RM / A-WAH / WAH / PUMP stages (`firmware_fx.mod1`, types 4 to 11), boxed:
    /// the context, ring and scratch arrays are several KB.
    fw_mod1_rest: Option<Box<fw_mod1_rest::FwMod1Rest>>,
    /// Frames per call of the firmware RM / A-WAH / WAH / PUMP stage: 2 (default) or 4 (the live
    /// oracle pass, `fx_live_native --pass-frames 4`).
    pub mod1_rest_frames: usize,
    /// Frames per call the layer's unit gives the RM / A-WAH / WAH / PUMP routines and the Amp EQ
    /// tone stack (`firmware_fx.eq_unit_calls`): twice the ARM's
    /// block count word (VERIFIED boot words: 1 block for the organ and piano units, 2 for the
    /// synth units; a call processes exactly `2 x count` frames, `docs/research/fx-mod1-call-count.md`).
    /// 2 here; the engine sets 4 on the synth chains. Used only with `firmware_fx.mod1_unit_calls`
    /// and `firmware_fx.eq_unit_calls`.
    pub mod1_unit_frames: usize,
    /// This chain belongs to an organ layer, whose unit differs from the synth and piano ones (it
    /// keeps a drive stage under amp type 7, `clean_drive_active`). Set by the engine, never copied.
    pub(crate) organ_unit: bool,
    /// The firmware chorus (`firmware_fx.mod2`), boxed: the ring is 4 KB.
    fw_mod2: Option<Box<fw_mod2::FwMod2Stage>>,
    /// The delay feedback chorus (`firmware_fx.delay_fb_chorus`).
    delay_chorus: fw_delay_chorus::DelayChorus,
    fw_vibe: Option<Box<fw_vibe_stage::FwVibeStage>>,
    /// The firmware `PHAS` / `FLANG` / `ENS` / `SPIN` stages (`firmware_fx.mod2`, types 0 to 3, 8 to 11).
    fw_law: Option<Box<fw_mod2_law_stage::FwLawStage>>,
    /// Which of the three boxes above processes frames. The others stay allocated (parked) so a
    /// type change re-initialises a box in place (TD-18: no allocation or free in `process_frame`).
    fw_mod2_live: modulation::Mod2Live,
    fw_comp: Option<fw_stage::FwCompressorStage>,
    fw_amp: Option<fw_amp_stage::FwAmpStage>,
    /// The synth units' cabinets from the user's update file (`firmware_fx.synth_cab`), handed in
    /// at setup time.
    synth_cabs: Option<&'static fw_synth_cab::SynthCabs>,
    /// Runs the firmware amp stage at the DSP frame rate (`set_fx_rate_match`), default on (D176)
    /// when the host rate is supported.
    fw_rate_match: Option<Box<RateMatch>>,
    /// The same converter for the firmware reverb routines (D410): their delay lines are counted in
    /// DSP frames of `F = 43,402 Hz`, so per host frame every echo would come 10.6 % early. A second
    /// instance because the converter keeps stream state. Switched with `set_fx_rate_match`.
    fw_rate_match_rvb: Option<Box<RateMatch>>,
    /// A third converter for the Amp EQ and compressor (`FirmwareFx::eq_comp_rate`).
    fw_rate_match_tone: Option<Box<RateMatch>>,
    /// The converters while the rate match is off, so switching it back on on the audio
    /// thread allocates nothing (D481).
    fw_rate_match_parked: [Option<Box<RateMatch>>; 3],
    /// Frames per call of the firmware Amp EQ tone stack: 2 (default, `0x1243F4`, the piano and
    /// organ units) or 4 (`0x124497`, the routine the synth units install; 2 more frames of
    /// latency). Used only with `firmware_fx.eq`.
    pub eq_frames: usize,
    /// The firmware Amp EQ (`firmware_fx.eq`), built when first needed.
    fw_eq: Option<fw_eq::FwEqStage>,
    /// The firmware drive of a layer with no amp model (`firmware_fx.clean_drive`).
    fw_clean_drive: Option<fw_clean_drive_stage::FwCleanDriveStage>,
    /// Firmware Amp LP24 / HP24 (`FirmwareFx::lp24`), built on first use.
    fw_lp24: Option<fw_lp24::FwLp24>,
    /// The firmware Spring reverb (`firmware_fx.reverb`), built when first needed.
    fw_reverb: Option<Box<FwReverb>>,
    /// The firmware multi-tap reverb (`firmware_fx.reverb`, `kRvbType` 2..11), built when first
    /// needed and retyped in place afterwards.
    fw_reverb_multi: Option<Box<FwReverbMulti>>,
    fw_comp_amount: f32,
    /// `kCmpResponse` last written to the firmware compressor (opt-in `compressor_response`).
    fw_comp_fast: bool,
    clock_bpm: f32,
    /// Opt-in `FirmwareFx::pump_clock_law`: the PNO clock word, owned by the chain so it runs on
    /// every processed frame (Mod 1 off, PUMP type change, not yet synced) like the DSP's.
    pump_clock: fw_pump_clock::FwClock,
    pump_clock_word: u32,
    /// Opt-in skip of the rack while its layer is silent (`set_idle_skip`), default off.
    idle: idle_skip::IdleSkip,
    bypass_ramp: bypass::BypassRamp,
    dyn1: mod1_dynamic::Mod1Dyn,
    spin: mod2_spin::SpinState,
    mod1_phase: f32,
    wah_state_l: [f32; 2],
    wah_state_r: [f32; 2],
    mod2_phase: f32,
    mod2_buf_l: Box<[f32]>,
    mod2_buf_r: Box<[f32]>,
    mod2_write_idx: usize,
    phaser_ap_l: [f32; 4],
    phaser_ap_r: [f32; 4],
    phaser_fb: [f32; 2],
    cab_lp: Biquad,
    cab_hp: Biquad,
    cab_mid: Biquad,
    cab_shelf: Biquad,
    cab_cache: Option<(AmpCabinet, bool)>,
    flt_a: Biquad,
    flt_b: Biquad,
    /// Last designed `[mode, freq_hz, res]` for LP24/HP24 (`NaN` forces first design).
    flt_cache: [f32; 3],
    eq_bass: Biquad,
    eq_mid: Biquad,
    eq_treble: Biquad,
    /// Last designed `[bass_db, mid_db, mid_hz, treble_db]` (`NaN` forces first design).
    eq_cache: [f32; 4],
    comp_env: f32,
    delay_buf_l: Box<[f32]>,
    delay_buf_r: Box<[f32]>,
    delay_write_idx: usize,
    delay_smoothed_samples: f32,
    dfx_phase: f32,
    dfx_buf_l: Box<[f32]>,
    dfx_buf_r: Box<[f32]>,
    dfx_idx: usize,
    dfx_ap: Box<[[f32; 512]; 4]>,
    dfx_ap_idx: [usize; 4],
    /// The firmware `SPACE` stage after the delay (`FirmwareFx::delay_fb_space`).
    delay_space: fw_delay_space::DelaySpace,
    /// The firmware `VIBE` stage after the delay (`FirmwareFx::delay_fb_vibe`).
    delay_vibe: fw_delay_vibe::DelayVibe,
    /// The firmware `FLAM` stage after the delay (`FirmwareFx::delay_fb_flam`).
    delay_flam: fw_delay_flam::DelayFlam,
    delay_lp_state: [f32; 2],
    /// Firmware feedback filter of `FirmwareFx::delay_fb_filter`.
    fw_delay_filter: fw_delay_fb::FeedbackFilter,
    /// Level ratio and packed storage of `FirmwareFx::delay_line`.
    fw_delay_line: fw_delay_line::FwDelayLine,
    /// Low-pass and time glide of `FirmwareFx::delay_analog_fw`, and the engine type of the unit
    /// (set by the engine; its low-pass cutoff differs).
    fw_delay_analog: fw_delay_analog::FwDelayAnalog,
    pub(crate) delay_unit: fw_delay_analog::DelayUnit,
    delay_hp_state: [f32; 2],
    fdn_bufs: Box<[[f32; FDN_BUF_LEN]; FDN_SIZE]>,
    fdn_write_indices: [usize; FDN_SIZE],
    fdn_lp_states: [f32; FDN_SIZE],
    rev_ap_bufs: Box<[[f32; 512]; FDN_SIZE]>,
    rev_ap_indices: [usize; FDN_SIZE],
    reverb_chorale_phase: f32,
    rev_predelay: reverb_variation::RevPredelay,
}

impl LayerFxChain {
    /// A chain for host rate `sample_rate`. Unless the host is at [`CANON_RATE_HZ`] (or outside
    /// the converter's range) the chain runs at that rate behind a [`CanonRate`] converter, so
    /// its output does not depend on the host rate (D329).
    pub fn new(sample_rate: f32) -> Self {
        Self::build(sample_rate, true)
    }

    /// A chain that runs at `sample_rate` itself, without the D329 converter. For harnesses that
    /// compare the per-frame firmware stages with the oracle at the firmware frame rate.
    pub fn new_native(sample_rate: f32) -> Self {
        Self::build(sample_rate, false)
    }

    fn build(sample_rate: f32, convert: bool) -> Self {
        let host = sample_rate.max(8000.0);
        // D329: the chain runs at the canonical rate behind a converter unless the host is there.
        let canon = (convert && host != CANON_RATE_HZ && CanonRate::supports(host))
            .then(|| Box::new(CanonRate::new(host)));
        let fs = if canon.is_some() { CANON_RATE_HZ } else { host };
        // VERIFIED (D101, D203, D308): 7 of 8 firmware chain defaults (64/127, 95/127, 250 ms, 999 Hz);
        // D410: reverb_mix is the boot word `kRvbAmt` 38 / 127 too, since the reverb is the
        // firmware routine (VERIFIED boot word, D308 `fx-defaults-flip.md`).
        let default_delay_ms = 250.0;
        Self {
            sample_rate: fs,
            canon,
            mod1_type: Mod1Type::Off,
            mod1_rate_hz: 4.0,
            mod1_amount: 0.503937,
            mod1_variation: false,
            mod1_ped: false,
            mod1_ped_pos: 0.5,
            mod1_sync_beats: None,
            mod1_program_beats: None,
            mod2_type: Mod2Type::Off,
            mod2_rate_hz: 0.8,
            mod2_amount: 0.503937,
            mod2_variation: false,
            amp_cabinet: AmpCabinet::Off,
            amp_variation: false,
            amp_fw_coeffs: false,
            eq_filter_res: 0.0,
            drive_amount: 0.0,
            eq_bass_db: 0.0,
            eq_mid_db: 0.0,
            eq_mid_freq_hz: 999.0,
            eq_mid_freq_index: None,
            eq_treble_db: 0.0,
            comp_enabled: false,
            comp_amount: 0.748031,
            comp_fast: false,
            delay_enabled: false,
            delay_time_ms: default_delay_ms,
            delay_clock_sync: false,
            delay_subdivision: DelaySubdivision::DottedEighth,
            delay_sync_beats: None,
            delay_analog: false,
            delay_ping_pong: false,
            delay_filter: DelayFilterMode::Off,
            delay_fx: DelayFeedbackFx::Off,
            delay_fx_variation: false,
            delay_feedback: 0.503937,
            delay_feedback_knob: 0.503937,
            delay_mix: 0.503937,
            reverb_model: ReverbModel::Stage,
            reverb_color: ReverbColor::Normal,
            reverb_variation: false,
            fw_reverb_predelay: false,
            // VERIFIED: ARM boot word `kRvbAmt` 38 (D308); was 0.15 (ASSUMED) before D410.
            reverb_mix: 38.0 / 127.0,
            program_loaded: false,
            bypass_reverb: false,
            bypass: false,
            bypass_ramp: bypass::BypassRamp::new(fs),
            morph: FxMorphSet::default(),
            firmware_fx: FirmwareFx::DEFAULT,
            delay_rate_raw: None,
            mod1_rate_raw: None,
            mod1_rate_frac: 0.0,
            mod1_type_raw: None,
            mod2_rate_raw: None,
            mod2_type_raw: None,
            fw_mod1: None,
            fw_mod1_rest: None,
            mod1_rest_frames: 2,
            mod1_unit_frames: 2,
            organ_unit: false,
            fw_mod2: None,
            delay_chorus: Default::default(),
            fw_vibe: None,
            fw_law: None,
            fw_mod2_live: modulation::Mod2Live::None,
            fw_comp: None,
            fw_amp: None,
            synth_cabs: None,
            fw_rate_match: RateMatch::supports(fs).then(|| Box::new(RateMatch::new(fs))),
            fw_rate_match_rvb: RateMatch::supports(fs).then(|| Box::new(RateMatch::new(fs))),
            fw_rate_match_tone: RateMatch::supports(fs).then(|| Box::new(RateMatch::new(fs))),
            fw_rate_match_parked: [None, None, None],
            eq_frames: 2,
            fw_eq: None,
            fw_clean_drive: None,
            fw_lp24: None,
            fw_reverb: None,
            fw_reverb_multi: None,
            fw_comp_amount: 0.0,
            fw_comp_fast: false,
            clock_bpm: 120.0,
            pump_clock: fw_pump_clock::FwClock::default(),
            pump_clock_word: 0,
            idle: idle_skip::IdleSkip::default(),
            dyn1: mod1_dynamic::Mod1Dyn::new(),
            spin: mod2_spin::SpinState::new(),
            mod1_phase: 0.0,
            wah_state_l: [0.0; 2],
            wah_state_r: [0.0; 2],
            mod2_phase: 0.0,
            mod2_buf_l: vec![0.0; MOD2_LINE_LEN].into_boxed_slice(),
            mod2_buf_r: vec![0.0; MOD2_LINE_LEN].into_boxed_slice(),
            mod2_write_idx: 0,
            phaser_ap_l: [0.0; 4],
            phaser_ap_r: [0.0; 4],
            phaser_fb: [0.0; 2],
            cab_lp: Biquad::identity(),
            cab_hp: Biquad::identity(),
            cab_mid: Biquad::identity(),
            cab_shelf: Biquad::identity(),
            cab_cache: None,
            flt_a: Biquad::identity(),
            flt_b: Biquad::identity(),
            flt_cache: [f32::NAN; 3],
            eq_bass: Biquad::identity(),
            eq_mid: Biquad::identity(),
            eq_treble: Biquad::identity(),
            eq_cache: [f32::NAN; 4],
            comp_env: 0.0,
            delay_buf_l: vec![0.0; DELAY_LINE_LEN].into_boxed_slice(),
            delay_buf_r: vec![0.0; DELAY_LINE_LEN].into_boxed_slice(),
            delay_write_idx: 0,
            delay_smoothed_samples: default_delay_ms * 0.001 * fs,
            dfx_phase: 0.0,
            dfx_buf_l: vec![0.0; DFX_BUF_LEN].into_boxed_slice(),
            dfx_buf_r: vec![0.0; DFX_BUF_LEN].into_boxed_slice(),
            dfx_idx: 0,
            dfx_ap: crate::heap_array::zeroed_rows::<4, 512>(),
            dfx_ap_idx: [0; 4],
            delay_space: Default::default(),
            delay_vibe: Default::default(),
            delay_flam: Default::default(),
            delay_lp_state: [0.0; 2],
            fw_delay_filter: fw_delay_fb::FeedbackFilter::default(),
            fw_delay_line: fw_delay_line::FwDelayLine::default(),
            fw_delay_analog: fw_delay_analog::FwDelayAnalog::default(),
            delay_unit: fw_delay_analog::DelayUnit::default(),
            delay_hp_state: [0.0; 2],
            fdn_bufs: crate::heap_array::zeroed_rows::<FDN_SIZE, FDN_BUF_LEN>(),
            fdn_write_indices: [0; FDN_SIZE],
            fdn_lp_states: [0.0; FDN_SIZE],
            rev_ap_bufs: crate::heap_array::zeroed_rows::<FDN_SIZE, 512>(),
            rev_ap_indices: [0; FDN_SIZE],
            reverb_chorale_phase: 0.0,
            rev_predelay: reverb_variation::RevPredelay::new(),
        }
    }

    /// Drives Morph-assigned parameters from the live `Wheel` / `A.T.` / `CtrlPed` state.
    ///
    /// Allocation-free; parameters with all-zero deltas are left untouched.
    pub fn apply_morph(&mut self, ctrl: &MorphControllers) {
        let m = self.morph;
        if morph_active(&m.mod1_rate) {
            let v = m.mod1_rate.evaluate(ctrl);
            self.mod1_rate_hz = mod1_rate_hz_of_norm(self.mod1_type, v);
            if self.firmware_fx.mod1_rate_morph {
                self.set_mod1_rate_steps(v * 127.0);
            }
        }
        if morph_active(&m.mod1_amount) {
            self.mod1_amount = m.mod1_amount.evaluate(ctrl);
        }
        if morph_active(&m.mod2_rate) {
            let v = m.mod2_rate.evaluate(ctrl);
            self.mod2_rate_hz = 0.1 + v * 9.9;
            // The firmware Mod 2 reads the 7 bit rate word, not `mod2_rate_hz` (D163).
            if self.mod2_rate_raw.is_some() {
                self.mod2_rate_raw = Some((v.clamp(0.0, 1.0) * 127.0).round() as u8);
            }
        }
        if morph_active(&m.mod2_amount) {
            self.mod2_amount = m.mod2_amount.evaluate(ctrl);
        }
        if morph_active(&m.eq_mid_freq) {
            let norm = m.eq_mid_freq.evaluate(ctrl);
            self.eq_mid_freq_hz = eq_freq_hz_from_norm(norm);
            self.eq_mid_freq_index = Some((norm.clamp(0.0, 1.0) * 127.0).round() as u8);
        }
        if morph_active(&m.amp_drive) {
            self.drive_amount = m.amp_drive.evaluate(ctrl);
        }
        if morph_active(&m.delay_mix) {
            self.delay_mix = m.delay_mix.evaluate(ctrl);
        }
        if morph_active(&m.delay_feedback) {
            self.delay_feedback_knob = m.delay_feedback.evaluate(ctrl);
            self.delay_feedback = self.delay_feedback_knob.min(0.95);
        }
        if morph_active(&m.reverb_amount) {
            self.reverb_mix = m.reverb_amount.evaluate(ctrl);
        }
        if morph_active(&m.delay_rate) && self.delay_rate_raw.is_some() {
            // VERIFIED (ARM run, `docs/research/morph-fw-vs-native.md` s7): the firmware sums the
            // depths in 14 bit steps, clamps to 0..16383 and the handler `0xC010C514` rounds the
            // Q16.16 value to the nearest integer before the time table.
            self.delay_rate_raw = Some((m.delay_rate.evaluate(ctrl) * 16_383.0).round() as u16);
        }
    }

    /// Default on since D176: runs the firmware Amp drive and cabinet at the DSP frame rate 43,402 Hz instead of
    /// once per host frame (`fw_rate_match`, `docs/research/brightness-downstream-oracle.md`).
    /// Switching it off parks the converters and switching it on brings them back cleared, so
    /// neither allocates (D481). Only a chain whose `sample_rate` changed since they were built,
    /// or that never had them, builds kernel tables here.
    /// Adds about 0.8 ms of latency on layers whose amp runs the firmware stage; the host rate is
    /// the chain's `sample_rate` at the time of the call. `false` restores the per-host-frame path.
    /// A host rate `RateMatch::supports` rejects keeps the per-host-frame path (`on` is ignored).
    pub fn set_fx_rate_match(&mut self, on: bool) {
        let fs = self.sample_rate;
        let [amp, rvb, tone] = &mut self.fw_rate_match_parked;
        RateMatch::switch(&mut self.fw_rate_match, amp, on, fs);
        RateMatch::switch(&mut self.fw_rate_match_rvb, rvb, on, fs);
        RateMatch::switch(&mut self.fw_rate_match_tone, tone, on, fs);
    }

    /// Switches the idle skip (`--fx-idle-skip`, D161) on or off: a rack whose input has been
    /// silent for a while and whose output has died away returns silence without running.
    pub fn set_idle_skip(&mut self, on: bool) {
        self.idle.set(on, self.sample_rate);
    }

    /// Whether [`Self::set_idle_skip`] is on.
    pub fn idle_skip(&self) -> bool {
        self.idle.enabled()
    }

    /// Whether [`Self::set_fx_rate_match`] is on.
    pub fn fx_rate_match(&self) -> bool {
        self.fw_rate_match.is_some()
    }

    /// Share of the last frame that went through the rack: `1.0` on, `0.0` bypassed, fading in between
    /// (the 5 ms bypass ramp). The engine uses it to keep a bypassed layer out of the shared reverb.
    pub fn wet_share(&self) -> f32 {
        self.bypass_ramp.wet()
    }

    /// Processes a single stereo frame `[left, right]` through all 5 layer FX stages at `bpm`.
    /// Behind the converter of a host that is not at [`CANON_RATE_HZ`] the whole chain runs at
    /// that rate (D329); a host at it takes the path below unchanged.
    pub fn process_frame_with_bpm(&mut self, frame: [f32; 2], bpm: f32) -> [f32; 2] {
        match self.canon.take() {
            None => self.process_native(frame, bpm),
            Some(mut c) => {
                let out = c.process_frame(frame, |f| self.process_native(f, bpm));
                self.canon = Some(c);
                out
            }
        }
    }

    /// The chain at its own rate (`sample_rate`), one call per frame of that rate.
    fn process_native(&mut self, frame: [f32; 2], bpm: f32) -> [f32; 2] {
        if self.firmware_fx.pump_clock_law {
            // The PNO accumulator never stops: it steps on every frame, skipped or bypassed.
            self.pump_clock_word = self.pump_clock.advance(
                1.0,
                f64::from(self.sample_rate),
                fw_pump_clock::arm_increment(f64::from(bpm)),
            );
        }
        let wet = self.bypass_ramp.advance(self.bypass);
        if wet == 0.0 {
            return frame;
        }
        if self.idle.skips(frame) {
            return [0.0, 0.0];
        }
        let mut out = self.process_frame_stages(frame, bpm);
        self.idle.observe(frame, out);
        if wet < 1.0 {
            out = [
                frame[0] + wet * (out[0] - frame[0]),
                frame[1] + wet * (out[1] - frame[1]),
            ];
        }
        out
    }

    fn process_frame_stages(&mut self, frame: [f32; 2], bpm: f32) -> [f32; 2] {
        let inv_fs = 1.0 / self.sample_rate;
        self.clock_bpm = bpm;
        let [l1, r1] = self.process_mod1(frame[0], frame[1], inv_fs);
        let [l2, r2] = self.process_mod2(l1, r1, inv_fs);
        let [l3, r3] = self.process_amp_eq_comp(l2, r2, inv_fs);
        let [l4, r4] = self.process_delay(l3, r3, bpm, inv_fs);
        if self.bypass_reverb {
            return [l4, r4];
        }
        self.process_reverb(l4, r4, inv_fs)
    }

    /// Processes a single stereo frame `[left, right]` through all 5 layer FX stages (120 BPM default).
    pub fn process_frame(&mut self, frame: [f32; 2]) -> [f32; 2] {
        self.process_frame_with_bpm(frame, 120.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_chain_passes_finite_audio() {
        let mut fx = LayerFxChain::new(48_000.0);
        for n in 0..512 {
            let x = (n as f32 * 0.03).sin() * 0.5;
            let [l, r] = fx.process_frame([x, x]);
            assert!(l.is_finite() && r.is_finite());
        }
    }
}
