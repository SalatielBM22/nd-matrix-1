//! D363: the exact Ladder24 pole (`--synth-ladder-rate`) and the 0.25 oscillator constant ahead of
//! the filter (`--synth-osc-pre-filter`) are the default render of an engine built from
//! [`FirmwareOptions`]; `--legacy-synth-ladder-rate` and `--legacy-synth-osc-pre-filter` restore
//! the pre-D363 output bit for bit. The synth layers of a bare `Stage4Engine` keep the old
//! defaults (like `fw_lfo_law`): the CLI options set them.

use super::p_table::PWave;
use super::*;
use crate::engine::Stage4Engine;
use crate::render_opts::FirmwareOptions;

/// Boxxx layer A (Ladder24, white noise, 35 Hz cutoff) with the two D363 switches left alone.
fn configure_boxxx(s: &mut SynthLayer) {
    s.chain = SynthChain::FirmwareStrip;
    s.p_table = Some(PTableSpec::BUILTIN.table());
    s.p_wave = PWave::Noise;
    s.strip_stage = Some(FwStage::Noise);
    s.strip_stages = true;
    s.filter_model = FilterModel::Ladder24;
    s.cutoff_hz = 35.0;
    s.resonance = 0.85;
    s.filter_env_amount = 0.5827;
    s.filter_env_dedicated = true;
    s.filter_env_attack_sec = 0.0005;
    s.filter_env_decay_sec = 0.068;
    s.attack_sec = 0.0005;
    s.decay_sec = 0.34;
    s.sustain_level = 0.0;
    s.fw_ladder_law = true;
    s.fw_env_law = true;
}

/// FNV-1a over the bit patterns of 4,800 frames (100 ms) of note 43.
fn render_hash(s: &mut SynthLayer) -> u64 {
    s.note_on(43, 100);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for _ in 0..4_800 {
        let f = s.render_frame();
        for v in [f[0], f[1]] {
            for b in v.to_bits().to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

/// The hash of the layer an engine gets from `args` (the CLI path).
fn engine_hash(args: &[&str]) -> u64 {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut e = Stage4Engine::new(48_000.0);
    FirmwareOptions::from_args(&args).unwrap().apply_to(&mut e);
    configure_boxxx(&mut e.synth_a);
    render_hash(&mut e.synth_a)
}

/// The pre-D363 `--synth-ladder-rate --synth-osc-pre-filter` render, set on the layer directly.
fn layer_hash(rate: bool, pre: bool) -> u64 {
    let mut s = SynthLayer::new(48_000.0);
    configure_boxxx(&mut s);
    s.fw_ladder_rate = rate;
    s.fw_osc_pre_filter = pre;
    render_hash(&mut s)
}

#[test]
fn the_default_render_is_the_old_flagged_render() {
    let flagged = layer_hash(true, true);
    assert_eq!(engine_hash(&[]), flagged);
    assert_eq!(
        engine_hash(&["--synth-ladder-rate", "--synth-osc-pre-filter"]),
        flagged
    );
    assert_ne!(
        flagged,
        layer_hash(false, false),
        "the switches must change the render"
    );
}

#[test]
fn the_legacy_flags_restore_the_old_default_render() {
    assert_eq!(
        engine_hash(&[
            "--legacy-synth-ladder-rate",
            "--legacy-synth-osc-pre-filter"
        ]),
        layer_hash(false, false)
    );
    // each switch alone is its own render
    assert_eq!(
        engine_hash(&["--legacy-synth-osc-pre-filter"]),
        layer_hash(true, false)
    );
    assert_eq!(
        engine_hash(&["--legacy-synth-ladder-rate"]),
        layer_hash(false, true)
    );
}

/// `--legacy-synth-ladder-step` is the pre-D337 stepping: it has to win over the D363 exact pole
/// (which ignores `fw_ladder_host_rate`), so the render is the layer with both ladder switches off
/// and only the oscillator constant still ahead of the filter.
#[test]
fn legacy_ladder_step_wins_over_the_exact_pole_default() {
    let mut s = SynthLayer::new(48_000.0);
    configure_boxxx(&mut s);
    s.fw_ladder_rate = false;
    s.fw_ladder_host_rate = false;
    s.fw_osc_pre_filter = true;
    let pre_d337 = render_hash(&mut s);
    assert_eq!(engine_hash(&["--legacy-synth-ladder-step"]), pre_d337);
    assert_ne!(
        pre_d337,
        engine_hash(&[]),
        "the flag must change the default render"
    );
}
