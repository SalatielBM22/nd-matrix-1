//! `FirmwareFx::mod_fx_laws` is the engine default since D380 (opt-in D314, health guard D367,
//! owner approval 2026-12-21): the exact RM / A-WAH rate laws run on a default chain, and the
//! switch off (`--legacy-mod-fx-laws`) restores the 44-knot interpolation.

use super::*;

fn chain(laws: bool, ty: u8, rate: u8) -> LayerFxChain {
    let mut fx = LayerFxChain::new(48_000.0);
    fx.firmware_fx = FirmwareFx {
        mod_fx_laws: laws,
        ..FirmwareFx::DEFAULT
    };
    fx.mod1_type = Mod1Type::Tremolo;
    fx.mod1_type_raw = Some(ty);
    fx.mod1_rate_raw = Some(rate);
    fx.mod1_amount = 1.0;
    fx
}

fn run(fx: &mut LayerFxChain, n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|k| fx.process_mod1(0.5 + 0.4 * (k as f32 * 0.011).sin(), 0.5, 1.0 / 48_000.0))
        .collect()
}

#[test]
fn the_laws_are_on_in_parity_all_and_a_new_engine_and_off_in_the_older_sets() {
    let bb = std::hint::black_box;
    assert!(bb(FirmwareFx::DEFAULT).mod_fx_laws && bb(FirmwareFx::PARITY).mod_fx_laws);
    assert!(bb(FirmwareFx::ALL).mod_fx_laws);
    assert!(!bb(FirmwareFx::OFF).mod_fx_laws && !bb(FirmwareFx::LEGACY).mod_fx_laws);
    assert!(!bb(FirmwareFx::PRE_PARITY).mod_fx_laws);
    let e = crate::engine::Stage4Engine::new(48_000.0);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.mod_fx_laws));
    // the other two modulation paths of D365 stay opt-in
    let d = bb(FirmwareFx::DEFAULT);
    assert!(!d.pump_clock_law && !d.chorus_ext40);
}

#[test]
fn a_default_chain_runs_the_exact_rm_and_awah_laws_and_the_switch_off_does_not() {
    // RM v = 116 lies between two knots of the 44-knot table (the exact ARM word differs by 1.3 %);
    // A-WAH is `(v / 256)^2` against the interpolated knots, so a few rates are tried.
    for (ty, rates) in [(4u8, &[116u8][..]), (6, &[20, 70, 116][..])] {
        let mut moved = false;
        for &rate in rates {
            let (mut on, mut off) = (chain(true, ty, rate), chain(false, ty, rate));
            let mut dflt = chain(false, ty, rate);
            dflt.firmware_fx = FirmwareFx::DEFAULT;
            let (yon, yoff, ydef) = (
                run(&mut on, 6000),
                run(&mut off, 6000),
                run(&mut dflt, 6000),
            );
            assert_eq!(
                ydef, yon,
                "type {ty} rate {rate}: the default is the laws on"
            );
            moved |= yon != yoff;
        }
        assert!(moved, "type {ty}: the laws change the render");
    }
}
