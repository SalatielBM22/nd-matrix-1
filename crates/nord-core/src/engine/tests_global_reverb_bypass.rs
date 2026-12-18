//! GLOBAL Reverb and the rack bypass: a bypassed layer neither feeds the shared reverb nor
//! hears it, and the send fades with the layer's 5 ms bypass ramp (no cut).

use super::*;
use crate::fx::ReverbModel;

const BLOCK: usize = 4_800;

fn engine(bypass: &[usize], global: bool) -> Stage4Engine {
    let mut e = Stage4Engine::new(48_000.0);
    for fx in e.fx_chains.iter_mut() {
        fx.reverb_model = ReverbModel::Hall;
        fx.reverb_mix = 1.0;
    }
    for &i in bypass {
        e.fx_chains[i].bypass = true;
    }
    if global {
        e.fx_sharing.reverb_global = Some(0);
    }
    e
}

fn block(e: &mut Stage4Engine) -> Vec<f32> {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    e.process_block(&mut l, &mut r);
    l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect()
}

/// Lets the 5 ms bypass fades finish before the note starts.
fn settle(e: &mut Stage4Engine) {
    block(e);
}

#[test]
fn a_bypassed_layer_is_dry_under_global_reverb() {
    let render = |global: bool| {
        // Only Synth A (chain 4) sounds and is bypassed; the other racks are on.
        let mut e = engine(&[4], global);
        settle(&mut e);
        e.synth_a.note_on(60, 100);
        (block(&mut e), block(&mut e))
    };
    assert_eq!(
        render(true),
        render(false),
        "the shared reverb still colours a bypassed layer"
    );
}

#[test]
fn the_shared_reverb_still_colours_a_layer_that_is_on() {
    let render = |global: bool| {
        let mut e = engine(&[], global);
        e.synth_a.note_on(60, 100);
        (block(&mut e), block(&mut e))
    };
    assert_ne!(render(true), render(false), "global reverb has no effect");
}

#[test]
fn every_rack_bypassed_is_dry_under_global_reverb() {
    let render = |global: bool| {
        let mut e = engine(&[0, 1, 2, 3, 4, 5, 6], global);
        settle(&mut e);
        e.synth_a.note_on(60, 100);
        (block(&mut e), block(&mut e))
    };
    assert_eq!(render(true), render(false));
}

#[test]
fn bypassing_the_last_rack_lets_the_shared_reverb_ring_out() {
    // A has the shared reverb at full mix, B has it at 0: they differ only by the reverb. When
    // the last rack is bypassed the reverb input fades over 5 ms and the tail rings on, so A and
    // B still differ after the switch (a cut would make them equal at once).
    let run = |reverb_mix: f32| {
        let mut e = engine(&[], true);
        e.fx_chains[0].reverb_mix = reverb_mix;
        e.synth_a.note_on(60, 100);
        block(&mut e);
        block(&mut e);
        e.synth_a.note_off(60);
        for fx in e.fx_chains.iter_mut() {
            fx.bypass = true;
        }
        block(&mut e)
    };
    let (a, b) = (run(1.0), run(0.0));
    let diff = a[..960]
        .iter()
        .zip(&b[..960])
        .map(|(x, y)| (x - y).abs())
        .fold(0.0f32, f32::max);
    assert!(
        diff > 1e-3,
        "the shared reverb was cut at once (max diff {diff})"
    );
}

fn max_step(v: &[f32]) -> f32 {
    v.chunks(2)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).abs())
        .fold(0.0, f32::max)
}

/// Switching the power of a TO ROTARY layer crossfades the rotary and the dry path (5 ms) in both
/// directions instead of switching on the flag.
#[test]
fn a_to_rotary_layer_changes_power_without_a_click() {
    for bypass_on in [true, false] {
        let mut e = Stage4Engine::new(48_000.0);
        e.fx_chains[4].amp_cabinet = crate::fx::AmpCabinet::ToRotary;
        e.fx_chains[4].bypass = !bypass_on;
        e.synth_a.note_on(60, 100);
        block(&mut e);
        let steady = block(&mut e);
        let steady_step = max_step(&steady[steady.len() - 3_000..]);
        e.fx_chains[4].bypass = bypass_on;
        let after = block(&mut e);
        // The last pre-switch frame joins the measured run, so a jump onto `after[0]` counts.
        let mut seq = steady[steady.len() - 2..].to_vec();
        seq.extend_from_slice(&after[..960]);
        let worst = max_step(&seq);
        assert!(
            worst <= steady_step * 2.0 + 1e-3,
            "bypass {bypass_on}: step {worst} vs steady {steady_step}"
        );
    }
}
