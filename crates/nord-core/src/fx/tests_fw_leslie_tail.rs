//! The 370 tap FIR0 tail in the firmware Leslie (`fw_leslie_tail.rs`).

use super::fw_leslie::FwLeslie;
use super::fw_leslie_ring::RingAdvance;
use super::fw_leslie_tail::{TailTaps, SW_TAPS, TAPS};
use std::sync::Arc;

fn tone(k: usize) -> f32 {
    0.3 * (k as f32 * 0.21).sin() + 0.1 * (k as f32 * 1.3).sin()
}

fn run(l: &mut FwLeslie, calls: usize) -> Vec<f32> {
    (0..calls)
        .flat_map(|k| {
            let (a, b) = (tone(2 * k), tone(2 * k + 1));
            l.process_block([a, a, b, b])
        })
        .collect()
}

fn taps(at: &[(usize, usize, f32)]) -> Arc<TailTaps> {
    let mut w = vec![0u32; 2 * TAPS];
    for &(cab, idx, v) in at {
        w[cab * TAPS + idx] = v.to_bits();
    }
    Arc::new(TailTaps::from_words(&w).unwrap())
}

#[test]
fn zero_taps_change_nothing_and_a_tap_acts_only_after_its_lag() {
    let calls = 40; // 80 frames
    let mut base = FwLeslie::new();
    let ref_out = run(&mut base, calls);
    let mut zero = FwLeslie::new();
    zero.set_tail(Some(taps(&[])));
    assert!(zero.has_tail());
    assert_eq!(
        run(&mut zero, calls),
        ref_out,
        "an all zero tail is the plain processor"
    );

    // the lag 32 tap of both cabinets: the first 32 frames (16 calls) are unchanged
    let mut one = FwLeslie::new();
    one.set_tail(Some(taps(&[(0, TAPS - 1, 0.01), (1, TAPS - 1, 0.01)])));
    let out = run(&mut one, calls);
    let first = 4 * SW_TAPS / 2; // 16 calls x 4 words
    assert_eq!(&out[..first], &ref_out[..first], "no tail before lag 32");
    let diff: f32 = out[first..]
        .iter()
        .zip(&ref_out[first..])
        .map(|(a, b)| (a - b).abs())
        .sum();
    assert!(diff > 0.0, "the tail reaches the output after lag 32");
    assert!(out.iter().all(|v| v.is_finite()));
}

#[test]
fn a_frozen_ring_ignores_the_tail_and_removing_it_restores_the_plain_output() {
    let mut f = FwLeslie::with_ring(RingAdvance::FROZEN);
    let plain = run(&mut f.clone(), 20);
    f.set_tail(Some(taps(&[(0, 5, 0.5)])));
    assert_eq!(run(&mut f.clone(), 20), plain);
    let mut g = FwLeslie::new();
    g.set_tail(Some(taps(&[(0, TAPS - 1, 0.5)])));
    g.set_tail(None);
    assert!(!g.has_tail());
    assert_eq!(run(&mut g, 20), run(&mut FwLeslie::new(), 20));
}
