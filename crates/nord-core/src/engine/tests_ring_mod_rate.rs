//! Mod 1 Ring Mod RATE is the carrier pitch (manual p.49), not a `0.1..15 Hz` LFO rate.

use super::*;
use crate::fx::Mod1Type;

fn program(raw: u8, rate: f32) -> crate::cbin::ProgramDecoded {
    let mut prog = crate::cbin::ProgramDecoded::default();
    let fx = &mut prog.synth.fx_a;
    fx.mod1_enabled = true;
    fx.mod1_type_raw = raw;
    fx.mod1_rate = rate;
    fx.mod1_amount = 1.0;
    prog
}

fn chain_of(e: &Stage4Engine, ty: Mod1Type) -> &LayerFxChain {
    e.fx_chains
        .iter()
        .find(|c| c.mod1_type == ty)
        .expect("chain with the type")
}

#[test]
fn a_loaded_ring_mod_carrier_is_audio_rate() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(4, 1.0));
    let hz = chain_of(&e, Mod1Type::RingMod).mod1_rate_hz;
    let (lo, hi) = crate::fx::RING_MOD_CARRIER_RANGE_HZ;
    assert!((hz - hi).abs() < 0.5 && hz > 2000.0, "{hz}");
    e.apply_program(&program(4, 0.0));
    assert_eq!(chain_of(&e, Mod1Type::RingMod).mod1_rate_hz, lo);
}

#[test]
fn an_lfo_type_keeps_the_slow_rate_law() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(0, 1.0));
    let hz = e
        .fx_chains
        .iter()
        .map(|c| c.mod1_rate_hz)
        .fold(0.0f32, f32::max);
    assert!((hz - 15.0).abs() < 1e-4, "{hz}");
}
