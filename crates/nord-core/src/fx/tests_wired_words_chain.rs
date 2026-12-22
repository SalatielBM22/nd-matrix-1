//! The three switches inside `LayerFxChain`: what each changes, and that the chain's delay with
//! both delay switches is the reference loop built from the oracle-checked kernels.

use super::fw_delay_fb::{FeedbackFilter, SendMatrix};
use super::*;

const FS: f32 = 48_000.0;
const DELAY: usize = 480; // 10 ms

fn chain(filter: bool, ping: bool) -> LayerFxChain {
    let mut fx = LayerFxChain::new(FS);
    fx.firmware_fx = FirmwareFx::OFF;
    fx.firmware_fx.delay_fb_filter = filter;
    fx.firmware_fx.delay_ping_pong = ping;
    fx.reverb_model = ReverbModel::Off;
    fx.delay_enabled = true;
    fx.delay_time_ms = 10.0;
    fx.delay_mix = 1.0;
    fx.delay_feedback = 0.6;
    fx.delay_filter = DelayFilterMode::Hp;
    fx.delay_ping_pong = true;
    fx.snap_delay_time(120.0);
    fx
}

fn input(n: usize) -> [f32; 2] {
    if n == 0 {
        [1.0, 0.0]
    } else {
        [0.0, 0.0]
    }
}

#[test]
fn chain_delay_is_the_reference_loop_of_the_checked_kernels() {
    let mut fx = chain(true, true);
    let mut line = vec![[0.0f32; 2]; 3000];
    let mut filter = FeedbackFilter::default();
    let matrix = SendMatrix::ping_pong(1.0, 0.6);
    for n in 0..2400 {
        let tap = if n >= DELAY {
            line[n - DELAY]
        } else {
            [0.0; 2]
        };
        let write = matrix.sends(input(n), tap);
        line[n] = filter.process(DelayFilterMode::Hp, 0.6, FS, write);
        let x = input(n);
        let want = [x[0] + tap[0], x[1] + tap[1]];
        let got = fx.process_frame(x);
        for ch in 0..2 {
            assert!(
                (got[ch] - want[ch]).abs() < 1e-4,
                "frame {n} ch {ch}: {} {}",
                got[ch],
                want[ch]
            );
        }
    }
}

// The tolerance covers the fractional read of a delay time that is not exactly 480 in f32.

/// Peak of the right channel around the second repeat (left to right crossing).
fn second_repeat_right(mut fx: LayerFxChain) -> f32 {
    (0..3 * DELAY)
        .map(|n| (n, fx.process_frame(input(n))[1].abs()))
        .filter(|&(n, _)| (2 * DELAY - 4..2 * DELAY + 40).contains(&n))
        .fold(0.0, |m, (_, v)| m.max(v))
}

#[test]
fn ping_pong_switch_crosses_at_unity_instead_of_the_feedback() {
    let engine = second_repeat_right(chain(false, false));
    let firmware = second_repeat_right(chain(false, true));
    assert!(engine > 0.0);
    assert!(
        (firmware / engine - 1.0 / 0.6).abs() < 0.02,
        "{firmware} / {engine}"
    );
}

#[test]
fn analog_ping_pong_repeats_still_fade_at_feedback_point_eight() {
    let mut fx = chain(false, true);
    fx.delay_analog = true;
    fx.delay_feedback = 0.8;
    fx.delay_filter = DelayFilterMode::Off;
    fx.snap_delay_time(120.0);
    let out: Vec<f32> = (0..250 * DELAY)
        .map(|n| {
            let x = if n == 0 { [0.01, 0.0] } else { [0.0; 2] };
            let y = fx.process_frame(x);
            y[0].abs().max(y[1].abs())
        })
        .collect();
    let peak = |r: std::ops::Range<usize>| out[r].iter().fold(0.0f32, |m, &v| m.max(v));
    let early = peak(DELAY - 4..3 * DELAY);
    let late = peak(240 * DELAY..250 * DELAY);
    assert!(late < 0.01 * early, "{late} against {early}");
}

#[test]
fn filter_switch_filters_the_first_repeat_too() {
    let first = |mut fx: LayerFxChain| {
        let mut peak = 0.0f32;
        for n in 0..DELAY + 40 {
            let y = fx.process_frame(input(n))[0];
            if n >= DELAY - 4 {
                peak = peak.max(y.abs());
            }
        }
        peak
    };
    let engine = first(chain(false, false));
    let firmware = first(chain(true, false));
    assert!((engine - 0.5).abs() < 0.05, "{engine}"); // mono input, unfiltered
    assert!(firmware < 0.99 * engine, "{firmware} against {engine}");
}

#[test]
fn compressor_response_switch_only_acts_on_a_fast_program() {
    let render = |switch: bool, fast: bool| -> Vec<[f32; 2]> {
        let mut fx = LayerFxChain::new(FS);
        fx.firmware_fx = FirmwareFx::OFF;
        fx.firmware_fx.compressor = true;
        fx.firmware_fx.compressor_row = true;
        fx.firmware_fx.compressor_response = switch;
        fx.comp_enabled = true;
        fx.comp_fast = fast;
        fx.comp_amount = 0.9;
        (0..9600)
            .map(|n| {
                let a = if n % 2400 < 400 { 0.9 } else { 0.02 };
                fx.process_frame([a * (n as f32 * 0.2).sin(); 2])
            })
            .collect()
    };
    let base = render(false, false);
    assert_eq!(base, render(false, true), "off: comp_fast is ignored");
    assert_eq!(base, render(true, false), "on, normal program: unchanged");
    assert_ne!(base, render(true, true));
}
