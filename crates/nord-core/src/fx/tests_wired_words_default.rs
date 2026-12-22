//! The opt-in firmware delay and compressor words leave the default render bit-identical: the
//! hash below was taken from the chain before the switches existed (`origin/main` 37940c5).

use super::*;

/// FNV-1a 64 of 1.0 s of a chain that uses every path the new switches touch: fast compressor,
/// ping-pong delay with a feedback filter, both filter modes off and on.
fn render_hash() -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for (filter, ping_pong) in [(DelayFilterMode::Off, false), (DelayFilterMode::Bp, true)] {
        let mut fx = LayerFxChain::new(48_000.0);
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
            }
        }
    }
    h
}

#[test]
fn default_chain_is_bit_identical_to_the_chain_before_the_switches() {
    assert_eq!(render_hash(), 0x5467_ace6_be06_ec39);
}
