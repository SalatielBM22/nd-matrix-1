//! Bit exactness of the native processor.
//!
//! Two kinds of test. Oracle tests run the compiled interpreter (the decoded firmware rows, built
//! from the user's OS update file) next to the native equations and compare every DM word of the
//! window, the weights and both output words after every call, with `assert_eq` and no tolerance;
//! they return early without the file. The synthetic test needs no file: it runs the native
//! equations on a generated parameter set (no firmware bytes) and compares a fingerprint that
//! was recorded from the interpreter on the same parameters (the oracle test below prints and
//! checks it), so every platform in CI pins the behaviour that the oracle verified.

use super::lane::{BASE, LEN};
use super::sums::WORDS;
use super::{FarfisaNative, LAYOUT, WEIGHT_BASE};
use crate::organ::b3_bass_fw::DM_BASE;
use crate::organ::farfisa_fw::{real_image, FarfisaFw, LATTICE_FLAG, PRESET, RING, RING_LEN};

pub(super) fn xorshift(s: &mut u32) -> u32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    *s
}

/// A float word with sign, exponent `e0..e0 + 4` (biased) and random fraction.
pub(super) fn fword(s: &mut u32, e0: u32) -> u32 {
    (xorshift(s) & 0x807F_FFFF) | ((e0 + xorshift(s) % 4) << 23)
}

/// A synthetic window and weight record: coefficients of magnitude 0.06 to 0.5 (stable enough
/// for tens of calls), the flag word set to `flag`, a few held weights.
pub(super) fn synthetic(seed: u32, flag: bool) -> (Vec<u32>, Vec<u32>) {
    let mut s = seed | 1;
    let mut win: Vec<u32> = (0..LEN).map(|_| fword(&mut s, 123)).collect();
    win[(LATTICE_FLAG - BASE) as usize] = if flag { 1.0f32.to_bits() } else { 0 };
    let mut w = vec![0u32; WORDS];
    for _ in 0..(3 + seed % 7) {
        w[xorshift(&mut s) as usize % WORDS] = fword(&mut s, 118);
    }
    (win, w)
}

/// The ring words of one call: 196 floats in `-0.25..0.25`, one in eight zero.
pub(super) fn ring_call(s: &mut u32) -> Vec<u32> {
    (0..2 * RING_LEN)
        .map(|_| {
            if xorshift(s).is_multiple_of(8) {
                0
            } else {
                (((xorshift(s) >> 8) as f32 / 16_777_216.0 - 0.5) * 0.5).to_bits()
            }
        })
        .collect()
}

fn fnv(h: &mut u64, v: u32) {
    *h = (*h ^ u64::from(v)).wrapping_mul(0x100_0000_01B3);
}

/// Runs the native equations on a synthetic scenario and fingerprints every output word and the
/// final window.
fn native_fingerprint(seed: u32, flag: bool, calls: usize) -> u64 {
    let (win, w) = synthetic(seed, flag);
    let rd = |a: u32| match a {
        BASE..=0xC_2E1F => win[(a - BASE) as usize],
        a if a >= WEIGHT_BASE && a < WEIGHT_BASE + WORDS as u32 => w[(a - WEIGHT_BASE) as usize],
        a => LAYOUT.iter().find(|l| l.0 == a).map_or(0, |l| l.1),
    };
    let mut n = FarfisaNative::from_reader(&rd).expect("layout");
    let mut s = seed ^ 0xABCD;
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for _ in 0..calls {
        n.set_ring_words(&ring_call(&mut s));
        n.step();
        n.out_words().iter().for_each(|&o| fnv(&mut h, o));
    }
    n.window_like_machine()
        .0
        .iter()
        .for_each(|&x| fnv(&mut h, x));
    h
}

/// Interpreter and native side by side on the same synthetic parameters; returns the fingerprint
/// of the interpreter's outputs and final window, computed like [`native_fingerprint`].
fn oracle_fingerprint(seed: u32, flag: bool, calls: usize) -> u64 {
    let image = real_image().expect("update file");
    let (win, w) = synthetic(seed, flag);
    let (mut reference, mut native) = (FarfisaFw::interpreter(&image), FarfisaFw::new(&image));
    assert!(native.is_native());
    for fw in [&mut reference, &mut native] {
        for (k, &x) in win.iter().enumerate() {
            fw.write(BASE + k as u32, x);
        }
        for (k, &x) in w.iter().enumerate() {
            fw.write(WEIGHT_BASE + k as u32, x);
        }
    }
    // the native copy was taken at construction: take the synthetic words in too
    let m = &reference.machine;
    native.native = FarfisaNative::from_machine(m);
    let mut s = seed ^ 0xABCD;
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for call in 0..calls {
        let ring = ring_call(&mut s);
        reference.set_ring_words(&ring);
        native.set_ring_words(&ring);
        let (a, b) = (reference.step(), native.step());
        assert_eq!(
            [a[0].to_bits(), a[1].to_bits()],
            [b[0].to_bits(), b[1].to_bits()],
            "output, seed {seed} call {call}"
        );
        assert_same_state(&reference, &native, &format!("seed {seed} call {call}"));
        for k in 0..4 {
            fnv(&mut h, reference.machine.rd(PRESET.0 + k));
        }
    }
    let m = &reference.machine;
    for k in 0..LEN as u32 {
        fnv(&mut h, m.rd(BASE + k));
    }
    h
}

/// Every window word, every weight and the four output words of both implementations equal.
fn assert_same_state(reference: &FarfisaFw, native: &FarfisaFw, what: &str) {
    let n = native.native.as_ref().expect("native");
    let win = n.window_like_machine();
    let base = (BASE - DM_BASE) as usize;
    let diffs: Vec<String> = (0..LEN)
        .filter(|&k| win.0[k] != reference.machine.mem[base + k])
        .map(|k| {
            format!(
                "{:#x}: native {:#x} oracle {:#x}",
                BASE as usize + k,
                win.0[k],
                reference.machine.mem[base + k]
            )
        })
        .collect();
    assert!(
        diffs.is_empty(),
        "{} window words differ, {what}: {:?}",
        diffs.len(),
        &diffs[..diffs.len().min(40)]
    );
    for k in 0..WORDS {
        assert_eq!(
            n.weights().word(k),
            reference.machine.rd(WEIGHT_BASE + k as u32),
            "weight {k}, {what}"
        );
    }
    let m = &reference.machine;
    assert_eq!(
        n.out_words(),
        [0, 1, 2, 3].map(|k| m.rd(PRESET.0 + k)),
        "output words, {what}"
    );
}

#[test]
fn from_reader_checks_the_record_layout() {
    let (win, w) = synthetic(7, false);
    let good = |a: u32| match a {
        BASE..=0xC_2E1F => win[(a - BASE) as usize],
        a if a >= WEIGHT_BASE && a < WEIGHT_BASE + WORDS as u32 => w[(a - WEIGHT_BASE) as usize],
        a => LAYOUT.iter().find(|l| l.0 == a).map_or(0, |l| l.1),
    };
    assert!(FarfisaNative::from_reader(&good).is_some());
    let moved = |a: u32| if a == LAYOUT[4].0 { 0xC_2CD9 } else { good(a) };
    assert!(FarfisaNative::from_reader(&moved).is_none());
}

#[test]
fn a_silent_ring_gives_silence_and_the_pointers_of_the_routine() {
    let (win, w) = synthetic(3, false);
    let rd = |a: u32| match a {
        BASE..=0xC_2E1F => win[(a - BASE) as usize],
        a if a >= WEIGHT_BASE && a < WEIGHT_BASE + WORDS as u32 => w[(a - WEIGHT_BASE) as usize],
        a => LAYOUT.iter().find(|l| l.0 == a).map_or(0, |l| l.1),
    };
    let mut n = FarfisaNative::from_reader(&rd).unwrap();
    n.step();
    let win = n.window_like_machine();
    assert_eq!(win.word(0xC_2C16), RING[1] + 0x62);
    assert_eq!(win.word(0xC_2C18), WEIGHT_BASE);
}

/// Fingerprints recorded from the interpreter by `native_equals_the_interpreter_on_synthetic_parameters`.
const PINNED: [(u32, bool, u64); 4] = [
    (1, false, 0x0b5d_f55b_d90d_7531),
    (2, true, 0x54ea_8c8f_78c3_23ee),
    (5, false, 0x4628_0605_4158_b7a2),
    (6, true, 0x6433_b50e_86ca_20e2),
];

#[test]
fn the_native_equations_reproduce_the_fingerprints_of_the_oracle() {
    for (seed, flag, want) in PINNED {
        assert_eq!(native_fingerprint(seed, flag, 40), want, "seed {seed}");
    }
}

#[test]
fn native_equals_the_interpreter_on_synthetic_parameters() {
    let Some(_) = real_image() else { return };
    for (seed, flag, want) in PINNED {
        let got = oracle_fingerprint(seed, flag, 40);
        println!("PIN {seed} {flag} {got:#x}");
        assert_eq!(got, want, "pinned fingerprint of seed {seed}");
    }
}

#[test]
fn native_equals_the_interpreter_on_the_oracle_goldens() {
    let Some(image) = real_image() else { return };
    for (csv, flag) in [
        (
            include_str!("../../../../../../docs/research/data/farfisa-fw-golden.csv"),
            false,
        ),
        (
            include_str!("../../../../../../docs/research/data/farfisa-fw-golden-flag1.csv"),
            true,
        ),
    ] {
        let (mut reference, mut native) = (FarfisaFw::interpreter(&image), FarfisaFw::new(&image));
        for fw in [&mut reference, &mut native] {
            for key in [60, 64, 67] {
                fw.set_key(key, 1.0);
            }
            fw.set_bias(true);
            fw.set_lattice_flag(flag);
        }
        let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
        for (call, l) in csv.lines().filter(|l| !l.starts_with('#')).enumerate() {
            let f: Vec<&str> = l.split(',').collect();
            let ring: Vec<u32> = f[3].split(' ').map(hex).collect();
            reference.set_ring_words(&ring);
            native.set_ring_words(&ring);
            let (a, b) = (reference.step(), native.step());
            assert_eq!([a[0].to_bits(), a[1].to_bits()], [hex(f[1]), hex(f[2])]);
            assert_eq!([b[0].to_bits(), b[1].to_bits()], [hex(f[1]), hex(f[2])]);
            assert_same_state(&reference, &native, &format!("golden call {call}"));
        }
    }
}

#[test]
fn native_equals_the_interpreter_on_random_keys_tabs_and_tables() {
    let Some(image) = real_image() else { return };
    for seed in 1..=6u32 {
        let mut s = seed.wrapping_mul(0x9E37_79B9) | 1;
        let (mut reference, mut native) = (FarfisaFw::interpreter(&image), FarfisaFw::new(&image));
        let mut held: Vec<u32> = Vec::new();
        for call in 0..120 {
            // key changes: a new key every 7 calls, the oldest released every 11
            if call % 7 == 0 {
                let key = 24 + xorshift(&mut s) % 85;
                let gain = 0.2 + (xorshift(&mut s) % 100) as f32 / 100.0;
                for fw in [&mut reference, &mut native] {
                    fw.set_key(key, gain);
                    fw.set_bias(true);
                }
                held.push(key);
            }
            if call % 11 == 5 && !held.is_empty() {
                let key = held.remove(0);
                for fw in [&mut reference, &mut native] {
                    fw.set_key(key, 0.0);
                }
            }
            // the lattice table flips every 40 calls, and a tab-like change of a gain word
            if call % 40 == 0 {
                for fw in [&mut reference, &mut native] {
                    fw.set_lattice_flag(call % 80 != 0);
                }
            }
            if call == 60 {
                let w = (0.75f32).to_bits();
                for fw in [&mut reference, &mut native] {
                    fw.write(0xC_2D5A, w);
                }
            }
            let ring = ring_call(&mut s);
            reference.set_ring_words(&ring);
            native.set_ring_words(&ring);
            let (a, b) = (reference.step(), native.step());
            assert_eq!(
                [a[0].to_bits(), a[1].to_bits()],
                [b[0].to_bits(), b[1].to_bits()],
                "seed {seed} call {call}"
            );
            assert_same_state(&reference, &native, &format!("seed {seed} call {call}"));
        }
    }
}

/// The oracle with the frame loop cut to one pass (the loop count row 2 becomes 1) against the
/// native equations for one frame: frame 0 alone is bit exact, so the second frame's use of the
/// states the first one stored is not what makes the whole call agree.
#[test]
fn one_frame_equals_the_interpreter_with_a_single_pass() {
    let Some(image) = real_image() else { return };
    let mut rows = image.rows.clone();
    let k = rows
        .iter()
        .position(|r| r[0] == crate::organ::b3_bass_fw::tables::kind::LOOP && r[1] == 2)
        .expect("frame loop");
    rows[k][1] = 1;
    let cut = crate::organ::farfisa_fw::FarfisaImage {
        csv: image.csv.clone(),
        rows,
    };
    for seed in [1u32, 4] {
        let (win, w) = synthetic(seed, seed % 2 == 0);
        let mut reference = FarfisaFw::interpreter(&cut);
        for (k, &x) in win.iter().enumerate() {
            reference.write(BASE + k as u32, x);
        }
        for (k, &x) in w.iter().enumerate() {
            reference.write(WEIGHT_BASE + k as u32, x);
        }
        let mut native = FarfisaFw::new(&image);
        native.native = FarfisaNative::from_machine(&reference.machine);
        let ring = ring_call(&mut (seed ^ 0xABCD));
        reference.set_ring_words(&ring);
        native.set_ring_words(&ring);
        reference.step();
        native.native.as_mut().unwrap().step_frames(1);
        let n = native.native.as_ref().unwrap();
        let win = n.window_like_machine();
        let base = (BASE - DM_BASE) as usize;
        let diffs: Vec<usize> = (0..LEN)
            .filter(|&k| win.0[k] != reference.machine.mem[base + k])
            // the pointer words the cut loop leaves behind are the routine's, not an equation's
            .filter(|&k| !(0xC_2C16..=0xC_2C19).contains(&(BASE as usize + k)))
            .collect();
        assert!(diffs.is_empty(), "seed {seed}: {diffs:x?}");
    }
}
