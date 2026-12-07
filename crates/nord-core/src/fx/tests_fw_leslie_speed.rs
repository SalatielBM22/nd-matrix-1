//! Fingerprints that pin the Leslie port's output while its executor is made cheaper.
//!
//! The hashes were taken from the executor before the page table of the memory windows (the
//! linear window scan), so equal hashes show that the speed work changed no output bit, on the
//! single precision path and on the 40-bit path, for every history ring behaviour.

use super::fw_ext40::Fp;
use super::fw_leslie::{FwLeslie, FwLeslieE40, Leslie};
use super::fw_leslie_ring::RingAdvance;

/// One input sample from an integer generator scaled by exact power of two steps: no `sin` or
/// other libm call, so the bits are the same on every platform (a sine input differed between
/// Windows and Linux / macOS).
fn input(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*state >> 8) as f32 / 16_777_216.0 - 0.5) * 0.4
}

/// FNV-1a over the output words of `calls` calls on that deterministic input.
fn fingerprint<F: Fp>(mut l: Leslie<F>, calls: usize) -> u64 {
    let (mut h, mut s) = (0xcbf2_9ce4_8422_2325u64, 12345u32);
    for _ in 0..calls {
        let io = [input(&mut s), input(&mut s), input(&mut s), input(&mut s)];
        for v in l.process_block(io) {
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
        (RingAdvance::ADVANCE, 0xaa5f_be14_c945_6967u64),
        (RingAdvance::PASS_RESET8, 0x0dbe_fd3b_e333_9e3b),
        (RingAdvance::FROZEN, 0x1491_092f_3d7d_1b55),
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
        0x60c6_4050_3cb9_438d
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
