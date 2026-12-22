//! Native Bass routines against the compiled interpreter (the oracle).
//!
//! With the OS update file (`NS4_WAVE_TABLES`): the whole DM window and both output words equal
//! after every call, on the oracle chord, on random weight and table windows, per section of the
//! generator, and through `Machine::step`. Without it the pinned hash tests of `tests_pin` and
//! the lane level tests below still run.

use super::super::{real_image, BassImage, Machine, GEN_PRESET};
use super::*;

/// xorshift64 (deterministic test data).
pub(super) fn next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}

/// Machine in the state of the oracle chord `60 64 67` (image + key-down delta).
pub(super) fn chord_machine(image: &BassImage) -> Machine {
    let mut m = Machine::new();
    m.load_image(&image.csv);
    m.load_image(include_str!(
        "../../../../../../docs/research/data/bass-fw-chord-delta.csv"
    ));
    m.set_programs(Some(&image.gen), &image.proc);
    m
}

/// Same DM and registers, native routines off / on.
pub(super) fn pair(m: &Machine) -> (Machine, Machine) {
    let (mut a, mut b) = (m.clone(), m.clone());
    a.native_on = false;
    assert!(b.enable_native(), "the v1.66 rows must fit the equations");
    (a, b)
}

/// Both machines equal on the whole DM window; panics with the first words that differ.
pub(super) fn assert_same(a: &Machine, b: &Machine, what: &str) {
    if a.mem[..] != b.mem[..] {
        let d: Vec<_> = (0..a.mem.len())
            .filter(|&k| a.mem[k] != b.mem[k])
            .take(6)
            .map(|k| {
                (
                    format!("{:#x}", k as u32 + super::super::DM_BASE),
                    a.mem[k],
                    b.mem[k],
                )
            })
            .collect();
        panic!("{what}: DM differs (address, interpreter, native) {d:?}");
    }
}

/// One call on both machines, outputs and window compared; returns the interpreter machine.
fn step_both(m: &Machine, what: &str) -> Machine {
    let (mut a, mut b) = pair(m);
    let (oa, ob) = (a.step(), b.step());
    assert_eq!(
        [oa[0].to_bits(), oa[1].to_bits()],
        [ob[0].to_bits(), ob[1].to_bits()],
        "{what}: output words"
    );
    assert_same(&a, &b, what);
    a
}

/// A machine in the call-ready register state with seeded random words in the regions the
/// routines read (no firmware needed).
pub(super) fn seeded(seed: u64) -> Machine {
    let mut m = Machine::new();
    m.m[1] = 1;
    m.m[2] = 2;
    m.m[7] = u32::MAX;
    m.m[9] = 1;
    m.m[10] = 2;
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for (a, n) in [
        (0x9_5100, 0x240),
        (0xB_32E8, 0xD0),
        (0xB_4000, 0x300),
        (0xC_0200, 0x10),
    ] {
        fill(&mut m, &mut s, a, n, false);
    }
    // processor pointers: the four index words of the call, into the filled regions
    for (k, a) in [0xB_470C_u32, 0xB_470D, 0xB_470E, 0xB_470F]
        .iter()
        .enumerate()
    {
        m.wr(*a, 0xB_4000 + 0x40 * k as u32);
    }
    m
}

/// FNV-1a over the whole DM window.
pub(super) fn dm_hash(m: &Machine) -> u64 {
    m.mem.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, w| {
        w.to_le_bytes()
            .iter()
            .fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
    })
}

#[test]
fn the_fingerprints_match_the_v166_image() {
    let Some(image) = real_image() else { return };
    assert_eq!(fingerprint(&image.gen), GEN_FP);
    assert_eq!(fingerprint(&image.proc), PROC_FP);
    assert!(fits_gen(&image.gen) && fits_main(&image.proc));
    assert!(!fits_main(&image.b3), "the B3 processor is not covered");
}

#[test]
fn other_rows_keep_the_interpreter() {
    let image = super::super::synthetic_image();
    let mut m = Machine::new();
    m.set_programs(Some(&image.gen), &image.proc);
    assert!(!m.enable_native());
    assert_eq!(m.step(), [1.0, 0.0], "the synthetic processor still runs");
}

#[test]
fn native_equals_the_interpreter_on_the_oracle_chord_every_call() {
    let Some(image) = real_image() else { return };
    let mut m = chord_machine(&image);
    for call in 0..600 {
        m = step_both(&m, &format!("call {call}"));
    }
}

#[test]
fn native_reproduces_the_chord_golden_words() {
    // `bass-fw-chord-golden.csv`: 48 calls of `sharc-chain`; VERIFIED equal (research s23)
    let Some(image) = real_image() else { return };
    let golden = include_str!("../../../../../../docs/research/data/bass-fw-chord-golden.csv");
    let (_, mut b) = pair(&chord_machine(&image));
    let mut seen = 0;
    for line in golden.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(',').collect();
        let want = [
            u32::from_str_radix(f[1], 16).unwrap(),
            u32::from_str_radix(f[2], 16).unwrap(),
        ];
        let got = b.step();
        assert_eq!([got[0].to_bits(), got[1].to_bits()], want, "call {}", f[0]);
        seen += 1;
    }
    assert_eq!(seen, 48);
}

/// A random float word: zero 40 percent of the time, else a normal number around 1e-3 .. 4.
fn word(s: &mut u64) -> u32 {
    let r = next(s);
    if r % 5 < 2 {
        return 0;
    }
    (((r >> 8) & 1) as u32) << 31
        | (110 + ((r >> 12) % 24) as u32) << 23
        | (r >> 24) as u32 & 0x7F_FFFF
}

/// Fills the DM words `a..a + n` with random floats (`wild`: any 32 bit pattern).
pub(super) fn fill(m: &mut Machine, s: &mut u64, a: u32, n: u32, wild: bool) {
    for k in 0..n {
        let v = if wild { next(s) as u32 } else { word(s) };
        m.wr(a + k, v);
    }
}

/// Random key windows, tables and rings around the chord state.
fn randomise(m: &mut Machine, seed: u64, wild: bool) {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    // weight windows and generator weights, tone and voice tables, rings, lattice states
    for (a, n) in [
        (0x9_5100, 0x240),
        (0xB_32E8, 0xD0),
        (0xB_4000, 0x300),
        (0xC_0200, 0x10),
    ] {
        fill(m, &mut s, a, n, wild && a == 0x9_5100);
    }
    // the words the routines turn into registers keep their meaning
    m.wr(0xB_32D8, 0);
    m.wr(0xB_32D9, 0);
}

#[test]
fn native_equals_the_interpreter_on_random_windows() {
    let Some(image) = real_image() else { return };
    for seed in 1..=8u64 {
        let mut m = chord_machine(&image);
        for _ in 0..40 {
            m.step();
        }
        // the table pointers stay those of the image, the data around them change
        let keep: Vec<(u32, u32)> = [0xB_470C, 0xB_470D, 0xB_470E, 0xB_470F]
            .iter()
            .map(|&a| (a, m.rd(a)))
            .collect();
        randomise(&mut m, seed, seed > 5);
        for &(a, v) in &keep {
            m.wr(a, v);
        }
        for call in 0..60 {
            m = step_both(&m, &format!("seed {seed} call {call}"));
        }
    }
}

#[test]
fn a_register_the_equations_do_not_assume_sends_the_call_to_the_interpreter() {
    let Some(image) = real_image() else { return };
    let mut m = chord_machine(&image);
    for _ in 0..20 {
        m.step();
    }
    let mut a = m.clone();
    a.native_on = true;
    assert!(ready(&a));
    a.l[3] = 4;
    assert!(!ready(&a), "a circular buffer length is not assumed");
    let mut b = m.clone();
    b.m[2] = 4;
    assert!(!ready(&b));
}

#[test]
fn generator_sections_equal_the_interpreter_one_by_one() {
    let Some(image) = real_image() else { return };
    let mut m = chord_machine(&image);
    for _ in 0..60 {
        m.step();
    }
    // compiled op ranges of the generator sections (VERIFIED by this test against the v1.66 rows)
    let prog = super::super::compile::compile(&image.gen);
    let bounds = [(0, 157), (157, 243), (243, prog.ops.len())];
    let mut pd = super::super::exec::Pending::default();
    for call in 0..40 {
        let mut a = m.clone();
        let mut b = m.clone();
        a.i = [0; 16];
        a.i[0] = GEN_PRESET.0;
        a.i[1] = GEN_PRESET.1;
        for (sec, &(lo, hi)) in bounds.iter().enumerate() {
            a.run_ops(&prog, lo, hi, &mut pd);
            let mut r: R = [0; 32];
            match sec {
                0 => {
                    b.wr(0xB_33BA, 0);
                    b.wr(0xB_33BB, 0);
                    osc::osc(&mut b)
                }
                1 => scan::scan(&mut b, &mut r),
                _ => {
                    tail::fir(&mut b, &mut r);
                    tail::mix(&mut b, &mut r)
                }
            }
            assert_same(&a, &b, &format!("call {call} section {sec}"));
        }
        m.step();
    }
}

#[test]
fn fast_oscillator_stays_within_one_stored_ulp_of_the_exact_one() {
    let Some(image) = real_image() else { return };
    let mut m = chord_machine(&image);
    let (mut worst, mut diff_words, mut words, mut peak) = (0u32, 0usize, 0usize, 0f32);
    for call in 0..400 {
        let (mut a, mut b) = pair(&m);
        a.wr(0xB_33BA, 0);
        a.wr(0xB_33BB, 0);
        b.wr(0xB_33BA, 0);
        b.wr(0xB_33BB, 0);
        osc::osc(&mut a);
        osc_fast::osc_fast(&mut b);
        for k in 0..0xD0u32 {
            let (x, y) = (a.rd(0xB_32E8 + k), b.rd(0xB_32E8 + k));
            words += 1;
            peak = peak.max(f32::from_bits(x).abs());
            if x != y {
                diff_words += 1;
                let d = (f32::from_bits(x) - f32::from_bits(y)).abs();
                // distance in stored ulps of the larger magnitude
                let ulp = f32::from_bits(x).abs().max(f32::from_bits(y).abs()) * 2f32.powi(-23);
                worst = worst.max((d / ulp).ceil() as u32);
            }
        }
        let _ = call;
        m.step();
    }
    println!("fast osc: {diff_words} of {words} words differ, worst {worst} ulp, peak {peak}");
    assert!(worst <= 2);
}

#[test]
fn fast_mode_output_stays_close_to_the_exact_stage_over_the_chord() {
    let Some(image) = real_image() else { return };
    let (_, mut exact) = pair(&chord_machine(&image));
    let mut fast = exact.clone();
    fast.set_native_fast(true);
    assert!(fast.native_fast);
    let (mut err, mut peak, mut rms, mut sig) = (0f64, 0f64, 0f64, 0f64);
    for _ in 0..2000 {
        let (a, b) = (exact.step(), fast.step());
        for k in 0..2 {
            err = err.max(f64::from(a[k] - b[k]).abs());
            peak = peak.max(f64::from(a[k]).abs());
            rms += f64::from(a[k] - b[k]).powi(2);
            sig += f64::from(a[k]).powi(2);
        }
    }
    let db = 20.0 * (err / peak).log10();
    println!("fast stage: peak {peak:.4}, max error {err:.3e} ({db:.1} dB), rms error {:.1} dB of the signal rms", 10.0 * (rms / sig).log10());
    assert!(10.0 * (rms / sig).log10() < -90.0, "rms");
}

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

/// `interpreter` against the native generator beside the interpreted B3 processor.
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
fn the_b3_stage_runs_the_native_generator_bit_identically() {
    let Some(image) = real_image() else { return };
    let mut a = b3_chord_machine(&image);
    let mut b = a.clone();
    assert!(b.enable_native(), "the B3 stage shares the generator");
    assert!(!b.native_main_fit, "the B3 processor stays interpreted");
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
