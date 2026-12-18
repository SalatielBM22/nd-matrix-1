//! `FirmwareFx::lp24` on `LayerFxChain`: the firmware pair replaces the engine's biquads for the
//! `LP24` / `HP24` amps, 4 frame latency, on by default since D323 (`--legacy-lp24` keeps the engine path).

use super::*;

const LP24_ONLY: FirmwareFx = FirmwareFx {
    lp24: true,
    ..FirmwareFx::OFF
};

fn chain(cab: AmpCabinet, fw: FirmwareFx) -> LayerFxChain {
    let mut fx = LayerFxChain::new(48_000.0);
    fx.reverb_model = ReverbModel::Off;
    fx.amp_cabinet = cab;
    fx.eq_mid_freq_hz = 1000.0;
    fx.eq_filter_res = 5.0;
    fx.firmware_fx = fw;
    fx
}

fn rms_db(fx: &mut LayerFxChain, cycles: f32) -> f32 {
    let n = 16_000;
    let (mut i2, mut o2) = (0.0f64, 0.0f64);
    for k in 0..n {
        let x = 0.1 * (std::f32::consts::TAU * cycles * k as f32).sin();
        let y = fx.process_frame([x, x])[0];
        if k >= n / 2 {
            i2 += f64::from(x * x);
            o2 += f64::from(y * y);
        }
    }
    (10.0 * (o2 / i2).log10()) as f32
}

#[test]
fn on_by_default_in_all_and_parity_and_off_in_the_legacy_sets() {
    let (d, all) = (
        std::hint::black_box(FirmwareFx::DEFAULT),
        std::hint::black_box(FirmwareFx::ALL),
    );
    let bb = std::hint::black_box;
    assert!(d.lp24 && all.lp24 && bb(FirmwareFx::PARITY).lp24);
    assert!(!bb(FirmwareFx::PRE_PARITY).lp24 && !bb(FirmwareFx::LEGACY).lp24);
    assert!(!bb(FirmwareFx::OFF).lp24);
    let mut f = FirmwareFx::OFF;
    f.enable_ports("lp24").unwrap();
    assert!(f.lp24 && f.port("lp24"));
}

#[test]
fn lp24_runs_the_firmware_pair_with_four_frames_latency() {
    let mut fx = chain(AmpCabinet::LpFilter, LP24_ONLY);
    let first: Vec<f32> = (0..4).map(|_| fx.process_frame([1.0, 1.0])[0]).collect();
    assert!(first.iter().all(|v| v.abs() < 1e-6), "{first:?}");
    assert!(fx.fw_lp24.is_some());
}

#[test]
fn lp24_and_hp24_filter_in_the_right_direction() {
    let mut lp = chain(AmpCabinet::LpFilter, LP24_ONLY);
    let (lo, hi) = (rms_db(&mut lp, 0.002), rms_db(&mut lp, 0.3));
    assert!(lo > hi + 20.0, "LP24 {lo} vs {hi}");
    let mut hp = chain(AmpCabinet::HpFilter, LP24_ONLY);
    let (lo, hi) = (rms_db(&mut hp, 0.0005), rms_db(&mut hp, 0.3));
    assert!(hi > lo + 20.0, "HP24 {hi} vs {lo}");
}

#[test]
fn default_keeps_the_engine_path_and_other_amps_do_not_build_the_stage() {
    let mut fx = chain(AmpCabinet::LpFilter, FirmwareFx::OFF);
    let _ = fx.process_frame([1.0, 1.0]);
    assert!(fx.fw_lp24.is_none());
    let mut twin = chain(AmpCabinet::Twin, LP24_ONLY);
    let _ = twin.process_frame([1.0, 1.0]);
    assert!(twin.fw_lp24.is_none());
}

/// D234: the table repeats 1000 Hz at indices 65 and 66; the program's exact index must reach the
/// stage (a semitone of cutoff apart), and a stale index after a Hz edit is ignored.
#[test]
fn the_exact_mid_freq_index_reaches_the_stage() {
    let run = |hint: Option<u8>, hz: f32| {
        let mut fx = chain(AmpCabinet::LpFilter, LP24_ONLY);
        fx.eq_mid_freq_hz = hz;
        fx.eq_mid_freq_index = hint;
        rms_db(&mut fx, 0.02)
    };
    let (a, b) = (run(Some(65), 1000.0), run(Some(66), 1000.0));
    assert!((a - b).abs() > 0.05, "indices 65 / 66 sound alike: {a} {b}");
    // No hint (GUI) and a stale hint fall back to the nearest step.
    assert_eq!(run(None, 1000.0), run(Some(10), 1000.0));
    assert_eq!(run(None, 1000.0), run(Some(65), 1000.0));
}

/// D323: `LayerFxChain::new` already carries the default (the firmware pair); the opt-out
/// (`lp24 = false`) is the engine path of before the flip, which builds no stage.
#[test]
fn a_new_chain_runs_the_firmware_pair_and_the_opt_out_the_engine_biquads() {
    let mut on = LayerFxChain::new(48_000.0);
    on.amp_cabinet = AmpCabinet::LpFilter;
    let mut off = LayerFxChain::new(48_000.0);
    off.amp_cabinet = AmpCabinet::LpFilter;
    off.firmware_fx.lp24 = false;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for k in 0..64 {
        let x = 0.2 * (0.05 * k as f32).sin();
        a.push(on.process_frame([x, x])[0]);
        b.push(off.process_frame([x, x])[0]);
    }
    assert!(on.fw_lp24.is_some() && off.fw_lp24.is_none());
    assert_ne!(a, b);
}

/// D323: the -3 dB corner (steady sine rms) of the firmware pair at 48 kHz, Mid count 0, index 65.
/// `rate_match` runs it once per DSP frame at `F`, off once per host frame; `fw = false` is the
/// engine biquad pair (opt-out).
fn lp24_corner_hz(fw: bool, rate_match: bool) -> f64 {
    let (mut lo, mut hi) = (100.0f64, 20_000.0f64);
    for _ in 0..14 {
        let mid = (lo * hi).sqrt();
        let mut fx = chain(
            AmpCabinet::LpFilter,
            FirmwareFx {
                lp24: fw,
                ..FirmwareFx::OFF
            },
        );
        fx.eq_mid_freq_index = Some(65);
        fx.set_fx_rate_match(rate_match);
        if f64::from(rms_db(&mut fx, (mid / 48_000.0) as f32)) > -3.0103 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo * hi).sqrt()
}

/// D323 / D314: the corner of the firmware pair is `F / 48 kHz = 1.106` higher at the host rate
/// without the rate match, and the default (rate matched) sits below the engine pair's corner at
/// the same knob. VERIFIED (this test): ratio of the two firmware corners within 1.09 .. 1.12.
/// EMPIRICAL: the engine pair measures 1195 Hz and the firmware pair 772 Hz at index 65 with
/// the rate match (ratio 0.646), recorded in `docs/research/default-flip-audit.md`.
#[test]
fn the_lp24_corner_follows_the_rate_scale_and_moves_from_the_engine_pair() {
    let (matched, unmatched) = (lp24_corner_hz(true, true), lp24_corner_hz(true, false));
    let r = unmatched / matched;
    assert!((1.09..1.12).contains(&r), "{matched} {unmatched} {r}");
    let engine = lp24_corner_hz(false, true);
    assert!(
        (engine / matched - 1.0).abs() > 0.05,
        "the flip changes the corner: {engine} {matched}"
    );
}
