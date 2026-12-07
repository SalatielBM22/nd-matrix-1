//! One bit exactness test per section of the native processor (needs the user's OS update file;
//! each returns early without it): after every call of random scenarios in both lattice tables
//! only the words one section writes are compared, so a failure names the section.

use super::lane::BASE;
use super::tests::{ring_call, synthetic};
use super::{FarfisaNative, WEIGHT_BASE};
use crate::organ::farfisa_fw::{real_image, FarfisaFw, PRESET};

/// Words written by each section (the window addresses of its states and results).
const SECTIONS: [(&str, &[(u32, u32)]); 5] = [
    // sums, bias, gains, matrix, two high pass sections, output gain
    ("mix", &[(0xC_2C20, 0xC_2C2B), (0xC_2D70, 0xC_2D75)]),
    // the two ladders and the DC blocking pair
    (
        "ladders",
        &[
            (0xC_2C2E, 0xC_2C2F),
            (0xC_2C3A, 0xC_2C3B),
            (0xC_2CB8, 0xC_2CCD),
        ],
    ),
    // chains 1 and 2 (both lattice tables) and their outputs
    ("chains", &[(0xC_2860, 0xC_288F), (0xC_2C30, 0xC_2C33)]),
    // the last ladder
    ("last ladder", &[(0xC_2C34, 0xC_2C35), (0xC_2CDA, 0xC_2CDF)]),
    // the output stage and its two output words per frame
    (
        "output",
        &[
            (0xC_2CD4, 0xC_2CD9),
            (0xC_2C3E, 0xC_2C3F),
            (0xC_2C42, 0xC_2C43),
        ],
    ),
];

/// A random scenario, both tables, comparing only the words of `section` after every call.
fn section_matches(section: usize) {
    let Some(image) = real_image() else { return };
    let (name, ranges) = SECTIONS[section];
    for seed in 1..=4u32 {
        let (win, w) = synthetic(seed, seed % 2 == 0);
        let mut reference = FarfisaFw::interpreter(&image);
        for (k, &x) in win.iter().enumerate() {
            reference.write(BASE + k as u32, x);
        }
        for (k, &x) in w.iter().enumerate() {
            reference.write(WEIGHT_BASE + k as u32, x);
        }
        let mut native = FarfisaFw::new(&image);
        native.native = FarfisaNative::from_machine(&reference.machine);
        let mut s = seed ^ 0xABCD;
        for call in 0..30 {
            let ring = ring_call(&mut s);
            reference.set_ring_words(&ring);
            native.set_ring_words(&ring);
            reference.step();
            native.step();
            let n = native.native.as_ref().unwrap();
            let win = n.window_like_machine();
            for &(lo, hi) in ranges {
                for a in lo..=hi {
                    assert_eq!(
                        win.word(a),
                        reference.machine.rd(a),
                        "section {name}, word {a:#x}, seed {seed} call {call}"
                    );
                }
            }
            if section == 4 {
                assert_eq!(
                    n.out_words(),
                    [0, 1, 2, 3].map(|k| reference.machine.rd(PRESET.0 + k))
                );
            }
        }
    }
}

#[test]
fn section_mix_is_bit_exact() {
    section_matches(0);
}
#[test]
fn section_ladders_is_bit_exact() {
    section_matches(1);
}
#[test]
fn section_chains_is_bit_exact() {
    section_matches(2);
}
#[test]
fn section_last_ladder_is_bit_exact() {
    section_matches(3);
}
#[test]
fn section_output_is_bit_exact() {
    section_matches(4);
}
