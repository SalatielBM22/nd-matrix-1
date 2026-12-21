//! Measurements that pin the native firmware reverb to the firmware routine (D357): the same
//! impulse goes through a `LayerFxChain` with the firmware reverb ports on (`--firmware-reverb`),
//! through the engine FDN (the current default) and through the word-verified firmware oracle
//! `FwReverbMulti` at the firmware rate, and the rows are compared (RT60 per band, first echo, wet/dry level, stereo
//! width). Used by `reverb_default_ab` and the tests below; nothing here reads firmware bytes or
//! audio files.
//!
//! The chain rate matches the reverb routine to the firmware frame rate (D357), so its times are
//! real seconds like the oracle's at `FW_FS`.
//!
//! Reference for the firmware numbers: `docs/research/lle-reverb-compare.md` (PR #1000, impulse at
//! mix 1.0, 48 kHz without the D329 converter: Hall T60 1.20 s, first echo 179.9 ms, Cathedral T60
//! 1.19 s, 252.2 ms; native FDN 3.44 s / 59.8 ms and 7.97 s / 77.2 ms).

use crate::reverb_measure::{energy, first_echo, rt60_bands, t60};
use nord_core::fx::{FwReverbMulti, LayerFxChain, ReverbColor, ReverbModel};

/// Host rate of the renders.
pub const HOST_FS: f64 = 48_000.0;
/// Firmware frame rate the oracle runs at (`CANON_RATE_HZ`).
pub const FW_FS: f64 = 43_402.34;
/// Impulse response length in frames (about 7.5 s at the host rate).
pub const IR_LEN: usize = 1 << 18;
/// Frames skipped before the wet-only measures (dry spike plus converter and routine latency).
pub const SKIP: usize = 400;

/// One row of reverb measures of an impulse response.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// T60 of the whole response (s).
    pub t60_s: f64,
    /// T60 per octave band (`reverb_measure::RT_BANDS`, s).
    pub bands_s: Vec<f64>,
    /// First sample at 5 % of the peak after `SKIP` (ms).
    pub echo_ms: f64,
    /// Wet energy over the energy of the unit impulse (dB).
    pub wet_db: f64,
    /// `side_rms / mid_rms` of the wet part (0 = mono).
    pub width: f64,
}

/// A chain of the engine (`LayerFxChain::new`) with one reverb type; `engine` runs the engine
/// FDN (both reverb ports off, the default today), otherwise the two firmware reverb ports are on
/// (`--firmware-reverb`, `--firmware-fx-ports reverb-mix`).
pub fn chain(engine: bool, model: ReverbModel, variation: bool, mix: f32) -> LayerFxChain {
    let mut fx = LayerFxChain::new(HOST_FS as f32);
    fx.firmware_fx.reverb = !engine;
    fx.firmware_fx.reverb_mix = !engine;
    fx.reverb_model = model;
    fx.reverb_variation = variation;
    fx.reverb_color = ReverbColor::Normal;
    fx.reverb_mix = mix;
    fx
}

/// Stereo impulse response of a chain (left and right channel).
pub fn chain_ir(fx: &mut LayerFxChain, n: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for k in 0..n {
        let x = f32::from(k == 0);
        let [a, b] = fx.process_frame([x, x]);
        l.push(a);
        r.push(b);
    }
    (l, r)
}

/// Stereo impulse response of the firmware oracle alone at `kRvbAmt` word `ui` (0..=127).
pub fn oracle_ir(rvb_type: usize, ui: f32, n: usize) -> (Vec<f32>, Vec<f32>) {
    let mut rv = FwReverbMulti::new(rvb_type).expect("covered type");
    rv.set_amount(ui, true);
    let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for k in 0..n {
        let x = f32::from(k == 0);
        let [a, b] = rv.process_frame([x, x]);
        l.push(a);
        r.push(b);
    }
    (l, r)
}

/// `side_rms / mid_rms` of a stereo pair.
pub fn width(l: &[f32], r: &[f32]) -> f64 {
    let (mut mid, mut side) = (0.0f64, 0.0f64);
    for (a, b) in l.iter().zip(r) {
        let (a, b) = (f64::from(*a), f64::from(*b));
        mid += (0.5 * (a + b)).powi(2);
        side += (0.5 * (a - b)).powi(2);
    }
    if mid <= 1e-20 {
        0.0
    } else {
        (side / mid).sqrt()
    }
}

/// Measures an impulse response at `rate`.
pub fn measure(l: &[f32], r: &[f32], rate: f64) -> Row {
    let (wl, wr) = (&l[SKIP..], &r[SKIP..]);
    let wet = energy(wl) + energy(wr);
    Row {
        t60_s: t60(wl, rate),
        bands_s: rt60_bands(wl, rate),
        echo_ms: (SKIP + first_echo(wl, 0.05)) as f64 / rate * 1000.0,
        wet_db: if wet <= 1e-20 {
            -200.0
        } else {
            10.0 * (wet / 2.0).log10()
        },
        width: width(wl, wr),
    }
}

/// The Booth..Cathedral models with their plain (`false`) and variation (`true`) type.
pub const MODELS: [(&str, ReverbModel, usize); 5] = [
    ("Booth", ReverbModel::Booth, 2),
    ("Room", ReverbModel::Room, 4),
    ("Stage", ReverbModel::Stage, 6),
    ("Hall", ReverbModel::Hall, 8),
    ("Cathedral", ReverbModel::Cathedral, 10),
];

/// Relative difference `|a - b| / b`.
pub fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs().max(1e-12)
}

/// Proposed tolerances of the firmware-reverb chain against the firmware oracle at the same type and amount
/// (EMPIRICAL: the margins the D329 converter and the 4-frame latency leave).
pub const TOL_T60_REL: f64 = 0.10;
/// First echo, relative.
pub const TOL_ECHO_REL: f64 = 0.05;
/// Wet level (dB).
pub const TOL_WET_DB: f64 = 1.0;
/// Stereo width (absolute).
pub const TOL_WIDTH: f64 = 0.08;

#[cfg(test)]
mod tests {
    use super::*;

    /// Mix 1.0 is `kRvbAmt` 127: wet only, `reverb_dry = 0`.
    const MIX: f32 = 1.0;

    fn rows(variation: bool, model: ReverbModel, type0: usize, engine: bool) -> (Row, Row) {
        let mut fx = chain(engine, model, variation, MIX);
        let (l, r) = chain_ir(&mut fx, IR_LEN);
        let got = measure(&l, &r, HOST_FS);
        let (ol, or) = oracle_ir(type0 + usize::from(variation), 127.0, IR_LEN);
        (got, measure(&ol, &or, FW_FS))
    }

    #[test]
    fn the_firmware_reverb_chain_follows_the_oracle_for_every_model() {
        // VERIFIED reference: `FwReverbMulti` is word for word equal to the sharc-fx oracle
        // (`tests_fw_rvbm_golden.rs`); tolerances are the proposed ones above.
        for (name, model, type0) in MODELS {
            for variation in [false, true] {
                let (got, o) = rows(variation, model, type0, false);
                let want = o;
                assert!(
                    rel(got.t60_s, want.t60_s) <= TOL_T60_REL,
                    "{name} v{variation}: T60 {:.2} vs {:.2}",
                    got.t60_s,
                    want.t60_s
                );
                for (b, (g, w)) in got.bands_s.iter().zip(&want.bands_s).enumerate() {
                    assert!(
                        rel(*g, *w) <= TOL_T60_REL + 0.05,
                        "{name} v{variation} band {b}: {g:.2} vs {w:.2}"
                    );
                }
                assert!(
                    rel(got.echo_ms, want.echo_ms) <= TOL_ECHO_REL,
                    "{name} v{variation}: echo {:.1} vs {:.1} ms",
                    got.echo_ms,
                    want.echo_ms
                );
                assert!(
                    (got.wet_db - want.wet_db).abs() <= TOL_WET_DB,
                    "{name} v{variation}: wet {:.1} vs {:.1} dB",
                    got.wet_db,
                    want.wet_db
                );
                assert!(
                    (got.width - want.width).abs() <= TOL_WIDTH,
                    "{name} v{variation}: width {:.2} vs {:.2}",
                    got.width,
                    want.width
                );
            }
        }
    }

    #[test]
    fn the_engine_fdn_misses_the_firmware_on_hall_and_cathedral() {
        // Failing-first partner: the engine FDN (the default today) must not meet the tolerances
        // of the test above, the PR #1000 gap (T60 3.4 s / 8.0 s against 1.2 s, echo 2.4 to 4.8x
        // too early).
        for (name, model, type0) in [MODELS[3], MODELS[4]] {
            let (got, o) = rows(false, model, type0, true);
            let want = o;
            assert!(rel(got.t60_s, want.t60_s) > 1.0, "{name}: {:.2}", got.t60_s);
            assert!(rel(got.echo_ms, want.echo_ms) > 0.3, "{name}");
        }
    }

    #[test]
    fn hall_and_cathedral_land_on_the_lle_note_numbers() {
        // EMPIRICAL (PR #1000 note, firmware oracle at 48 kHz without the converter): Hall
        // 1.20 s and 179.9 ms, Cathedral 1.19 s and 252.2 ms; at the firmware rate the times are
        // 48000 / 43402.34 = 1.106 times longer.
        let k = HOST_FS / FW_FS;
        for (model, t60_ref, echo_ref) in [
            (ReverbModel::Hall, 1.20, 179.9),
            (ReverbModel::Cathedral, 1.19, 252.2),
        ] {
            let mut fx = chain(false, model, false, MIX);
            let (l, r) = chain_ir(&mut fx, IR_LEN);
            let got = measure(&l, &r, HOST_FS);
            assert!(rel(got.t60_s, t60_ref * k) < 0.1, "{:.2}", got.t60_s);
            assert!(rel(got.echo_ms, echo_ref * k) < 0.05, "{:.1}", got.echo_ms);
        }
    }

    #[test]
    fn the_default_chain_is_the_engine_fdn_until_the_d22_guard_passes() {
        // D357: the owner decided on 2026-12-21 that the native reverb follows the firmware, but
        // the 17-clip guard mean went 3.397 to 3.436 (sine_pluck +0.59), so the default flip is
        // a separate commit (`FirmwareFx::DEFAULT = ALL`, `reverb_mix` 38 / 127, golden
        // re-baseline). This pin flips with it.
        let fx = LayerFxChain::new(HOST_FS as f32);
        assert!(!fx.firmware_fx.reverb && !fx.firmware_fx.reverb_mix);
        assert!((fx.reverb_mix - 0.15).abs() < 1e-6);
    }

    #[test]
    fn rel_and_width_helpers() {
        assert!((rel(1.1, 1.0) - 0.1).abs() < 1e-12);
        assert_eq!(width(&[1.0, 1.0], &[1.0, 1.0]), 0.0);
        assert!(width(&[1.0], &[-1.0]) == 0.0, "no mid, no ratio");
        assert!((width(&[1.0, 0.0], &[0.0, 1.0]) - 1.0).abs() < 1e-12);
    }
}
