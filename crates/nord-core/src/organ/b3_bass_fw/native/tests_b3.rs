//! The B3 stage (generator and processor `0x121E2B`) against the compiled interpreter.

use super::super::{real_image, BassImage, Machine};
use super::tests::{assert_same, fill, next, pair, randomise};
use super::*;

/// The B3 stage machine on the oracle chord: model 0 install, key-down `60 64 67`, the generator
/// and the B3 processor `0x121E2B`.
fn b3_chord_machine(image: &BassImage) -> Machine {
    let mut m = Machine::new();
    m.load_image(&image.csv);
    m.load_image(super::super::B3_INSTALL_DELTA);
    m.load_image(include_str!(
        "../../../../../../docs/research/data/b3-fw-chord-delta.csv"
    ));
    m.set_programs(Some(&image.gen), &image.b3);
    m
}

/// Every register an earlier routine could leave behind; the modifiers and lengths stay (they
/// are the constants [`ready`] checks).
fn scramble_registers(m: &mut Machine, s: &mut u64) {
    for d in m.d.iter_mut() {
        *d = next(s) >> 24;
    }
    for i in m.i.iter_mut() {
        *i = next(s) as u32;
    }
    m.mr = [i128::from(next(s)), i128::from(next(s))];
    m.an = [next(s) & 1 == 1; 2];
    m.az = [next(s) & 1 == 1; 2];
}

/// `interpreter` against the native generator and B3 processor.
fn b3_step_both(interpreter: &mut Machine, native: &mut Machine, what: &str) {
    assert!(
        ready(native),
        "{what}: the call falls back to the interpreter"
    );
    let (a, b) = (interpreter.step(), native.step());
    assert_eq!(
        [a[0].to_bits(), a[1].to_bits()],
        [b[0].to_bits(), b[1].to_bits()],
        "{what}: output words"
    );
    assert_same(interpreter, native, what);
}

#[test]
fn the_b3_stage_runs_native_bit_identically() {
    let Some(image) = real_image() else { return };
    let mut a = b3_chord_machine(&image);
    let mut b = a.clone();
    assert!(b.enable_native());
    assert_eq!(b.native_parts(), (true, true));
    assert!(!b.native_main_fit && b.native_b3_fit);
    let mut s = 0x51_7CC1_B727_220A;
    for call in 0..600 {
        if call >= 300 {
            // nothing may hang on what the generator leaves in the register file
            scramble_registers(&mut b, &mut s);
        }
        b3_step_both(&mut a, &mut b, &format!("call {call}"));
    }
}

#[test]
fn the_b3_stage_agrees_on_random_windows() {
    let Some(image) = real_image() else { return };
    for seed in 1..=8u64 {
        let mut a = b3_chord_machine(&image);
        for _ in 0..40 {
            a.step();
        }
        let keep: Vec<(u32, u32)> = [0xB_470C, 0xB_470D, 0xB_470E, 0xB_470F]
            .iter()
            .map(|&w| (w, a.rd(w)))
            .collect();
        randomise(&mut a, seed, seed > 5);
        for &(w, v) in &keep {
            a.wr(w, v);
        }
        let mut b = a.clone();
        assert!(b.enable_native());
        for call in 0..60 {
            b3_step_both(&mut a, &mut b, &format!("seed {seed} call {call}"));
        }
    }
}

/// The B3 processor branches (`if gt`, `if lt`, the clip) and both delay lines on random state:
/// the ring, the weights, the state words at `i2` / `i3` / `i7`, the delay lines and the lattice.
#[test]
fn the_b3_processor_agrees_on_random_state() {
    let Some(image) = real_image() else { return };
    for seed in 1..=24u64 {
        let mut a = b3_chord_machine(&image);
        for _ in 0..40 {
            a.step();
        }
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        for (at, n) in [
            (0x9_5100, 0x440),
            (0x9_55B0, 0x10),
            (0xB_3300, 0xB8),
            (0xB_4280, 0x480),
            (0xC_0200, 0x200),
        ] {
            fill(&mut a, &mut s, at, n, seed > 20);
        }
        let mut b = a.clone();
        assert!(b.enable_native());
        for call in 0..30 {
            b3_step_both(&mut a, &mut b, &format!("seed {seed} call {call}"));
        }
    }
}

#[test]
fn fast_b3_output_stays_close_to_the_exact_one() {
    let Some(image) = real_image() else { return };
    let mut m = b3_chord_machine(&image);
    // percussion on, so that the shaper drives its branches
    crate::organ::b3_perc_fw::for_each_perc_word(true, true, false, |a, v| m.wr(a, v));
    let (_, mut exact) = pair(&m);
    let mut fast = exact.clone();
    fast.set_native_fast(true);
    assert!(fast.native_fast);
    let (mut rms, mut sig) = (0f64, 0f64);
    for _ in 0..4000 {
        let (a, b) = (exact.step(), fast.step());
        for k in 0..2 {
            rms += f64::from(a[k] - b[k]).powi(2);
            sig += f64::from(a[k]).powi(2);
        }
    }
    let db = 10.0 * (rms / sig).log10();
    println!("fast B3: rms error {db:.1} dB of the signal rms");
    assert!(sig > 0.0 && db < -90.0, "{db}");
}
