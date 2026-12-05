//! Fingerprints that pin the Leslie port's output while its executor is made cheaper.
//!
//! The hashes were taken from the executor before the page table of the memory windows (the
//! linear window scan), so equal hashes show that the speed work changed no output bit, on the
//! single precision path and on the 40-bit path, for every history ring behaviour.

use super::fw_ext40::Fp;
use super::fw_leslie::{FwLeslie, FwLeslieE40, Leslie};
use super::fw_leslie_ring::RingAdvance;

/// FNV-1a over the output words of `calls` calls on a deterministic sine input.
fn fingerprint<F: Fp>(mut l: Leslie<F>, calls: usize) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for k in 0..calls {
        let x = 0.2 * (k as f32 * 0.0123).sin();
        for v in l.process_block([x, 0.7 * x, 0.9 * x, 0.3 * x]) {
            h = (h ^ u64::from(v.to_bits())).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

#[test]
fn the_single_precision_path_keeps_its_output_bits_for_every_ring() {
    // VERIFIED: hashes of the executor with the linear window scan (the commit before the page
    // table), 20,000 calls of 4 words each.
    for (ring, want) in [
        (RingAdvance::ADVANCE, 0xef54_ebb6_6817_5ad3u64),
        (RingAdvance::PASS_RESET8, 0x9451_84cc_8c49_a37f),
        (RingAdvance::FROZEN, 0xdd20_e186_8aad_0844),
    ] {
        assert_eq!(
            fingerprint(FwLeslie::with_ring(ring), 20_000),
            want,
            "{ring:?}"
        );
    }
}

#[test]
fn the_40_bit_path_keeps_its_output_bits() {
    assert_eq!(
        fingerprint(FwLeslieE40::new(), 5_000),
        0xf550_1bad_b6dc_3d7a
    );
}

#[test]
fn redundant_word_writes_change_nothing() {
    // The organ layer sets the speed and drive words every frame; the processor stores them
    // only when they change. Writing them before every call (the old behaviour) must give the
    // same output, with the words changing during the run.
    let mut lazy = FwLeslie::new();
    let mut eager = FwLeslie::new();
    for k in 0..3_000usize {
        let speed = [0x22b00 + 0x100 * (k as u32 / 700), 0x26000, 0x15d00];
        let drive = 0.244 * (k / 1_000) as f32;
        lazy.set_speed_words(speed);
        lazy.set_drive(drive);
        eager.force_words(speed, drive);
        let x = 0.2 * (k as f32 * 0.0371).sin();
        assert_eq!(
            lazy.process_block([x, 0.0, x, 0.0]).map(f32::to_bits),
            eager.process_block([x, 0.0, x, 0.0]).map(f32::to_bits),
            "call {k}"
        );
    }
}
