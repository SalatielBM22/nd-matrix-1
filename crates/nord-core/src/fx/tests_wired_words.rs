//! Null tests of the three wired word sets against the `sharc-fx` oracle
//! (`tests_wired_words_golden.rs`, `docs/research/fx-delay-feedback-words.md` s5).

use super::fw_delay_fb::{FeedbackFilter, SendMatrix};
use super::tests_wired_words_golden as g;
use super::*;
use crate::fx::fw_params::set_compressor_response;

const F_SY: f32 = 43_402.34;

fn f(w: u32) -> f32 {
    f32::from_bits(w)
}

/// Worst `|got - want|` over two equally long streams, relative to the peak of `want`.
fn worst(got: &[f32], want: &[u32]) -> f32 {
    assert_eq!(got.len(), want.len());
    let peak = want.iter().map(|&w| f(w).abs()).fold(1e-9, f32::max);
    let err = got
        .iter()
        .zip(want)
        .map(|(a, &b)| (a - f(b)).abs())
        .fold(0.0, f32::max);
    err / peak
}

#[test]
fn ping_pong_matrix_nulls_against_the_oracle_sends() {
    let m = SendMatrix::ping_pong(0.25, 100.0 / 127.0);
    let got: Vec<f32> = g::DLY_FRAMES
        .chunks(2)
        .zip(g::DLY_TAPS.chunks(2))
        .flat_map(|(x, p)| m.sends([f(x[0]), f(x[1])], [f(p[0]), f(p[1])]))
        .collect();
    let err = worst(&got, &g::DLY_SENDS);
    println!("ping-pong sends null: {err:e}");
    assert!(err < 3e-7, "relative error {err}");
}

#[test]
fn feedback_filter_nulls_against_the_oracle_states() {
    // The routine filters the sends of the previous call (zero before the first), two frames per
    // call; its state words are `s1 L, s1 R, s2 L, s2 R`.
    let mut filter = FeedbackFilter::default();
    let mut previous = [[0.0f32; 2]; 2];
    let mut got = Vec::new();
    for sends in g::DLY_SENDS.chunks(4) {
        for x in previous {
            filter.process(DelayFilterMode::Bp, 100.0 / 127.0, F_SY, x);
        }
        let s = filter.states();
        got.extend([s[0][0], s[1][0], s[0][1], s[1][1]]);
        previous = [[f(sends[0]), f(sends[1])], [f(sends[2]), f(sends[3])]];
    }
    let err = worst(&got, &g::DLY_STATES);
    println!("filter states null: {err:e}");
    assert!(err < 5e-6, "relative error {err}");
}

#[test]
fn response_words_null_against_the_oracle_compressor() {
    let run = |fast: bool| -> (FwCompressor, Vec<f32>) {
        let mut c = compressor_for_amount_row(100.0);
        set_compressor_response(&mut c, fast);
        let start = c;
        let mut out = Vec::new();
        for block in g::CMP_INPUT.chunks(8) {
            let mut b: [f32; 8] = std::array::from_fn(|i| f(block[i]));
            c.process_block(&mut b);
            out.extend(b);
        }
        (start, out)
    };
    let (start, fast) = run(true);
    for (n, (&a, &b)) in start.words().iter().zip(&g::CMP_CONTEXT).enumerate() {
        assert!(
            a.abs_diff(b) <= 2,
            "context word {n}: {a:#x} against {b:#x}"
        );
    }
    let err = worst(&fast, &g::CMP_OUTPUT);
    println!("compressor response null: {err:e}");
    assert!(err < 2e-6, "relative error {err}");
    let normal = worst(&run(false).1, &g::CMP_OUTPUT);
    println!("response 0 against response 1: {normal:e}");
    assert!(normal > 0.05, "response 0 has to differ: {normal}");
}
