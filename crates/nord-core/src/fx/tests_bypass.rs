//! Rack bypass (`LayerFxChain::bypass`): dry signal, frozen effect state, click-free switching.

use super::*;

const FS: f32 = 48_000.0;

fn loud_rack() -> LayerFxChain {
    let mut fx = LayerFxChain::new(FS);
    fx.delay_enabled = true;
    fx.delay_time_ms = 30.0;
    fx.delay_feedback = 0.6;
    fx.delay_mix = 1.0;
    fx.reverb_model = ReverbModel::Hall;
    fx.reverb_mix = 1.0;
    fx
}

fn tone(n: usize) -> [f32; 2] {
    let x = (n as f32 * 0.07).sin() * 0.4;
    [x, x]
}

fn run(fx: &mut LayerFxChain, from: usize, frames: usize) -> Vec<[f32; 2]> {
    (from..from + frames)
        .map(|n| fx.process_frame(tone(n)))
        .collect()
}

#[test]
fn default_is_not_bypassed() {
    assert!(!LayerFxChain::new(FS).bypass);
}

#[test]
fn bypassed_rack_with_loud_delay_and_reverb_is_dry() {
    let mut fx = loud_rack();
    let wet = run(&mut fx, 0, 4800);
    assert!(wet
        .iter()
        .enumerate()
        .any(|(n, o)| (o[0] - tone(n)[0]).abs() > 1e-3));
    fx.bypass = true;
    run(&mut fx, 4800, 2400); // ramp finishes
    let dry = run(&mut fx, 7200, 2400);
    for (k, o) in dry.iter().enumerate() {
        assert_eq!(*o, tone(7200 + k), "frame {k} is not dry");
    }
}

#[test]
fn rebypass_off_brings_the_effect_back() {
    let mut fx = loud_rack();
    fx.bypass = true;
    run(&mut fx, 0, 2400);
    fx.bypass = false;
    run(&mut fx, 2400, 2400);
    let back = run(&mut fx, 4800, 4800);
    assert!(back
        .iter()
        .enumerate()
        .any(|(n, o)| (o[0] - tone(4800 + n)[0]).abs() > 1e-3));
}

#[test]
fn switching_is_click_free() {
    let mut fx = loud_rack();
    run(&mut fx, 0, 9599);
    // Keep the last frame before the switch: a jump to the first bypassed frame must show too.
    let mut out = run(&mut fx, 9599, 1);
    fx.bypass = true;
    out.extend(run(&mut fx, 9600, 2400));
    let worst = out
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).abs())
        .fold(0.0, f32::max);
    assert!(worst < 0.1, "step of {worst} while bypassing");
}

#[test]
fn bypass_freezes_the_effect_state() {
    let mut fx = loud_rack();
    run(&mut fx, 0, 4800);
    fx.bypass = true;
    run(&mut fx, 4800, 2400); // ramp finishes
    let frozen = fx.delay_buf_l.clone();
    run(&mut fx, 7200, 2400);
    assert!(
        frozen.iter().any(|v| *v != 0.0),
        "delay line was never filled"
    );
    assert_eq!(
        frozen, fx.delay_buf_l,
        "a bypassed rack must not touch its delay line"
    );
}
