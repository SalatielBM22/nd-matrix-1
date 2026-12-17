//! D314: the LP24 / HP24 routine has no rate word, so the chain must run it once per DSP frame at
//! `F = 43,402.34 Hz` (rate match, default on). The reference is the bare stage fed a sine sampled
//! at `F`: the stage's response is the firmware's, only the clock differs.

use super::fw_lp24::{FwLp24, Lp24Mode};
use super::*;
use crate::organ::FIRMWARE_FRAME_RATE_HZ;

const LP24_ONLY: FirmwareFx = FirmwareFx {
    lp24: true,
    ..FirmwareFx::OFF
};

fn chain(cab: AmpCabinet, rate_match: bool) -> LayerFxChain {
    let mut fx = LayerFxChain::new(48_000.0);
    fx.reverb_model = ReverbModel::Off;
    fx.amp_cabinet = cab;
    fx.eq_mid_freq_hz = 1000.0;
    fx.eq_mid_freq_index = Some(65);
    fx.eq_filter_res = 5.0; // Mid count 0
    fx.firmware_fx = LP24_ONLY;
    fx.set_fx_rate_match(rate_match);
    fx
}

/// Amplitude of the steady output sine of `hz` for a source sampled at `fs`.
fn gain(fs: f64, hz: f64, mut f: impl FnMut([f32; 2]) -> [f32; 2]) -> f64 {
    let (mut s, mut c, mut n) = (0.0f64, 0.0f64, 0.0f64);
    for k in 0..30_000 {
        let ph = std::f64::consts::TAU * hz * f64::from(k) / fs;
        let y = f64::from(f([0.1 * ph.sin() as f32; 2])[0]);
        if k > 10_000 {
            s += y * ph.sin();
            c += y * ph.cos();
            n += 1.0;
        }
    }
    2.0 * (s * s + c * c).sqrt() / n / 0.1
}

fn db(g: f64) -> f64 {
    20.0 * g.log10()
}

/// Gain in dB of the bare stage at `F`, the chain at 48 kHz with the rate match, and without it.
fn three(cab: AmpCabinet, mode: Lp24Mode, hz: f64) -> (f64, f64, f64) {
    let mut bare = FwLp24::new(mode, 65.0, 0.0);
    let fw = db(gain(FIRMWARE_FRAME_RATE_HZ, hz, |x| bare.process_frame(x)));
    let mut on = chain(cab, true);
    let matched = db(gain(48_000.0, hz, |x| on.process_frame(x)));
    let mut off = chain(cab, false);
    let legacy = db(gain(48_000.0, hz, |x| off.process_frame(x)));
    (fw, matched, legacy)
}

#[test]
fn the_rate_matched_chain_has_the_firmware_response_in_hz() {
    let mut worst_legacy = 0.0f64;
    for (cab, mode) in [
        (AmpCabinet::LpFilter, Lp24Mode::Low),
        (AmpCabinet::HpFilter, Lp24Mode::High),
    ] {
        for hz in [300.0, 600.0, 900.0, 1200.0, 2000.0, 4000.0] {
            let (fw, matched, legacy) = three(cab, mode, hz);
            assert!(
                (fw - matched).abs() < 0.5,
                "{mode:?} {hz} Hz: firmware {fw:.2} dB, chain {matched:.2} dB"
            );
            worst_legacy = worst_legacy.max((fw - legacy).abs());
        }
    }
    // Without the match the corner sits fs / F = 1.106 higher: several dB near the corner.
    assert!(worst_legacy > 1.5, "legacy path differs by {worst_legacy}");
}
