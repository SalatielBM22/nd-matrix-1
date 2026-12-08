//! The typed Leslie port against the tagged port: equal state after every call.
//!
//! VERIFIED: two machines, one with `native = false` (the tagged chunks), one with the typed
//! chunks, run on the same input rows and speed words; every register (with its tag), pointer,
//! flag and memory word is equal after each call. The tagged port is the oracle-checked one
//! (`tests_fw_leslie_golden`).

use super::fw_ext40::{Fp, E40};
use super::fw_leslie_core::{Core, V};
use super::fw_leslie_ring::RingAdvance;

fn rows(n: usize, seed: u32) -> Vec<[f32; 4]> {
    let mut s = seed;
    let mut next = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((s >> 8) as f32 / 16_777_216.0 - 0.5) * 1.6
    };
    (0..n).map(|_| [next(), next(), next(), next()]).collect()
}

fn state<F: Fp>(c: &Core<F>) -> String {
    format!(
        "{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}",
        c.rg, c.i, c.m, c.l, c.b, c.an, c.az, c.tf, c.mem
    )
}

fn same_state<F: Fp>(calls: usize, seed: u32, speed: [u32; 3]) {
    same_state_with::<F>(calls, seed, speed, RingAdvance::ADVANCE, 0);
}

fn same_state_with<F: Fp>(calls: usize, seed: u32, speed: [u32; 3], ring: RingAdvance, drive: u32) {
    let mut gen = Core::<F>::new();
    let mut nat = Core::<F>::new();
    gen.native = false;
    nat.native = true;
    assert!(
        Core::<F>::new().native,
        "the constructor enables the typed port"
    );
    for c in [&mut gen, &mut nat] {
        c.set_speed_words(speed);
        c.set_ring(ring);
        if drive != 0 {
            c.set_drive_words(drive);
        }
    }
    for (k, row) in rows(calls, seed).into_iter().enumerate() {
        let a = gen.call(row);
        let b = nat.call(row);
        assert_eq!(
            a.map(f32::to_bits),
            b.map(f32::to_bits),
            "output of call {k}"
        );
        assert!(state(&gen) == state(&nat), "state after call {k}");
    }
}

#[test]
fn the_native_chunks_keep_the_state_of_the_generated_port_single_precision() {
    same_state::<f32>(600, 1, [0x22b00, 0x26000, 0x15d00]);
    same_state::<f32>(300, 2, [0x130500 * 3, 0x14CE00, 0x0b3a00]);
}

#[test]
fn the_native_chunks_keep_the_state_for_every_ring_and_drive_word() {
    for ring in [RingAdvance::PASS_RESET8, RingAdvance::FROZEN] {
        same_state_with::<f32>(
            200,
            4,
            [0x22b00 * 12, 0x26000 * 12, 0x15d00 * 12],
            ring,
            0x3F00_0000,
        );
    }
    same_state_with::<f32>(200, 5, [0, 0, 0], RingAdvance::ADVANCE, 0x3F80_0000);
}

#[test]
fn the_native_chunks_keep_the_state_of_the_generated_port_40_bit() {
    same_state::<E40>(300, 3, [0x22b00 * 7, 0x26000 * 5, 0x15d00 * 9]);
}

#[test]
fn the_direct_address_table_reads_and_writes_the_word_of_the_window_scan() {
    // overlapping, adjacent and separated windows: the first window that holds an address wins;
    // `[(11, 1), (10, 2)]` makes the pair at 10 come from the second window only
    for win in [
        vec![(10u32, 6u32), (14, 6), (30, 4), (100, 2)],
        vec![(11, 1), (10, 2)],
        vec![(5, 4), (9, 4), (8, 3)],
    ] {
        let mut base = Core::<f32>::blank(&win);
        for (k, w) in base.mem.iter_mut().enumerate() {
            *w = 0x1000 + k as u32;
        }
        for a in 0..140u32 {
            // reads: the scan slot (`slot` walks the windows, not the table) is the expectation
            let by_scan = |x: u32| base.slot(x).map_or(0, |(s, _)| base.mem[s]);
            assert_eq!(base.rd(a), by_scan(a), "{win:?} word {a}");
            let tagged = base.ld(a).map(|v| v.wd());
            assert_eq!(base.ld_w(a), tagged, "{win:?} pair load {a}");
            // writes: exactly the scan slot changes
            let mut one = base.clone();
            one.wr(a, 0xDEAD);
            let mut expect = base.mem.clone();
            if let Some((s, _)) = base.slot(a) {
                expect[s] = 0xDEAD;
            }
            assert_eq!(one.mem, expect, "{win:?} store {a}");
            // pair stores equal the tagged store
            let (mut x, mut y) = (base.clone(), base.clone());
            x.wr2_w(a, [0xAAAA, 0xBBBB]);
            y.wr2(a, [V::W(0xAAAA), V::W(0xBBBB)]);
            assert_eq!(x.mem, y.mem, "{win:?} pair store {a}");
        }
    }
}

#[test]
fn a_machine_with_too_wide_windows_falls_back_to_the_window_scan() {
    let mut c = Core::<f32>::blank(&[(0, 4), (1 << 25, 4)]);
    c.wr(2, 7);
    c.wr(1 << 25, 9);
    assert_eq!((c.rd(2), c.rd(1 << 25), c.rd(5)), (7, 9, 0));
    assert_eq!(c.ld_w(2), [7, 0]);
}
