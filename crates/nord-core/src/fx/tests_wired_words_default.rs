//! The delay filter opt-out (`--legacy-delay-fb-filter`, D1152) with the opt-in ping-pong matrix
//! and compressor words off reproduces the render of the chain before the switches existed: the
//! values below were taken from it (`origin/main` 37940c5). The hash was re-taken for D1232
//! (`FPACK` ties up; peak and RMS unchanged), from the Linux CI run.
//! As in `tests/golden_render.rs`, peak and RMS are checked everywhere; the exact bits only on
//! x86-64 Linux, where they were taken (other math libraries round differently).

use super::*;

const PEAK: f64 = 0.206_576_243;
const RMS: f64 = 0.037_447_002;

/// FNV-1a 64, peak and RMS of 1.0 s of a chain that uses every path the new switches touch: fast compressor,
/// ping-pong delay with a feedback filter, both filter modes off and on.
fn render_fingerprint() -> (u64, f64, f64) {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let (mut peak, mut sum, mut count) = (0f64, 0f64, 0u32);
    for (filter, ping_pong) in [(DelayFilterMode::Off, false), (DelayFilterMode::Bp, true)] {
        let mut fx = LayerFxChain::new(48_000.0);
        fx.firmware_fx.delay_fb_filter = false;
        fx.comp_enabled = true;
        fx.comp_fast = true;
        fx.comp_amount = 0.8;
        fx.delay_enabled = true;
        fx.delay_time_ms = 31.0;
        fx.delay_mix = 0.3;
        fx.delay_feedback = 0.7;
        fx.delay_filter = filter;
        fx.delay_ping_pong = ping_pong;
        fx.snap_delay_time(120.0);
        for n in 0..24_000_u32 {
            let x = if n % 4800 < 600 {
                (n as f32 * 0.11).sin() * 0.9
            } else {
                0.0
            };
            for s in fx.process_frame([x, 0.5 * x]) {
                h = (h ^ u64::from(s.to_bits())).wrapping_mul(0x100_0000_01b3);
                peak = peak.max(f64::from(s.abs()));
                sum += f64::from(s) * f64::from(s);
                count += 1;
            }
        }
    }
    (h, peak, (sum / f64::from(count)).sqrt())
}

#[test]
fn the_delay_filter_opt_out_matches_the_chain_before_the_switches() {
    let (hash, peak, rms) = render_fingerprint();
    println!("peak {peak:.9} rms {rms:.9}");
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-5 * b;
    assert!(near(peak, PEAK), "peak {peak}");
    assert!(near(rms, RMS), "rms {rms}");
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(hash, 0x190a_3701_3645_abb9);
    }
}
