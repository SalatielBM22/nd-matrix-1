//! OWNER: W3-NINT. Tier 3 against tiers 2 and 0 on programs built to contain the uop kinds the
//! general sweep meets rarely: the fused kinds (`CMP_GUARD_I`, `CMP_GUARD_R`, `TST_GUARD_I`,
//! `MOV_PAIR`, `LDR_PAIR`; the peephole pass makes them from the adjacent pairs of the
//! generator) and the multiplies `108..=111` (`MUL`, `MULS`, `MLA`, `MLAS`).
//!
//! Native code lowers the fused kinds as their expansion (`lower_flow/fused.rs`); the multiplies
//! have no native lowering yet, so a trace leaves for the interpreter at one and steps it
//! (`EXIT_STEPPED`), which the comparison proves exact. Each program is a counted loop (so the
//! trace has a back-edge and the budget expires at every position of it when swept) whose body
//! starts with a native uop (a trace that opens with an unsupported uop is not compiled).
//! The test fails when a kind never ran in a native trace, so the comparison cannot go vacuous.

use super::difftest::{case, Tally};
use crate::machine::sb::testgen::asm::{self as a, AL};
use crate::machine::sb::testgen::CODE;
use crate::machine::sb::testkit::Rng;
use crate::machine::sb::uop::k;

/// The kinds this module makes sure native traces meet.
pub(crate) const KINDS: [u8; 9] = [
    k::CMP_GUARD_I,
    k::CMP_GUARD_R,
    k::TST_GUARD_I,
    k::MOV_PAIR,
    k::LDR_PAIR,
    k::MUL,
    k::MULS,
    k::MLA,
    k::MLAS,
];

/// A data register (`r7` is the loop counter, `r8` the data base).
fn reg(rng: &mut Rng) -> u32 {
    rng.below(7)
}

/// A condition other than "always" and the `nv` space.
fn cond(rng: &mut Rng) -> u32 {
    rng.below(14)
}

/// `mul` or `mla`, `S` or not: `rd = rm * rs (+ rn)`.
fn mul(rng: &mut Rng) -> u32 {
    let (acc, s) = (rng.below(2), rng.below(2));
    let (rd, rn, rs, rm) = (reg(rng), reg(rng), reg(rng), reg(rng));
    AL << 28 | acc << 21 | s << 20 | rd << 16 | rn << 12 | rs << 8 | 0x90 | rm
}

/// One unit of the body: a self-contained group of words (a conditional branch skips only the
/// word after it, which is part of the unit).
fn unit(rng: &mut Rng, at: u32) -> Vec<u32> {
    let skip = |c: u32, at: u32| a::branch(c, false, at, at + 8);
    match rng.below(7) {
        0 => vec![
            a::mov_imm(reg(rng), rng.below(256)),
            a::mov_imm(reg(rng), rng.below(256)),
        ],
        1 => {
            let base = 4 * rng.below(0x3F0 / 4) as i32;
            vec![
                a::ldr(reg(rng), 8, base),
                a::ldr(reg(rng), 8, base + 4 * rng.below(8) as i32),
            ]
        }
        2 => vec![
            a::dp_imm(AL, 10, true, reg(rng), 0, 0, rng.biased() & 0xFF),
            skip(cond(rng), at + 4),
            a::add_imm(false, reg(rng), reg(rng), 1),
        ],
        3 => vec![
            a::dp_shift_imm(10, true, reg(rng), 0, reg(rng), 0, 0),
            skip(cond(rng), at + 4),
            a::sub_imm(false, reg(rng), reg(rng), 1),
        ],
        4 => vec![
            a::dp_imm(AL, 8, true, reg(rng), 0, 0, 1 << rng.below(8)),
            skip(cond(rng), at + 4),
            a::mov_imm(reg(rng), rng.below(256)),
        ],
        5 => vec![mul(rng)],
        _ => vec![a::add_imm(rng.flag(), reg(rng), reg(rng), rng.below(256))],
    }
}

/// A counted loop of `units` units: `mov r7,#n ; head: add r6,r6,#1 ; <units> ; subs r7,r7,#1 ;
/// bne head ; b .`.
pub(crate) fn program(rng: &mut Rng, units: usize) -> Vec<u32> {
    let mut w = vec![a::mov_imm(7, 2 + rng.below(6))];
    let head = CODE + 4 * w.len() as u32;
    w.push(a::add_imm(false, 6, 6, 1));
    for _ in 0..units {
        let at = CODE + 4 * w.len() as u32;
        let u = unit(rng, at);
        w.extend(u);
    }
    w.push(a::sub_imm(true, 7, 7, 1));
    let at = CODE + 4 * w.len() as u32;
    w.push(a::branch(1, false, at, head)); // bne
    let at = CODE + 4 * w.len() as u32;
    w.push(a::branch(AL, false, at, at));
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::sb::native::host_runs_native;

    #[test]
    fn the_generated_programs_are_deterministic_and_end_in_the_spin() {
        let p = program(&mut Rng::new(4), 8);
        assert_eq!(p, program(&mut Rng::new(4), 8));
        // `Rng::new` forces bit 0 of the seed, so seeds are spaced by 2
        assert_ne!(p, program(&mut Rng::new(6), 8));
        assert_eq!(
            p[p.len() - 1],
            a::branch(
                AL,
                false,
                CODE + 4 * (p.len() as u32 - 1),
                CODE + 4 * (p.len() as u32 - 1)
            )
        );
    }

    #[test]
    fn native_traces_with_fused_and_multiply_kinds_equal_tier_2_and_the_interpreter() {
        if !host_runs_native() {
            println!("skipped: this host cannot run native code (the fallback is asserted)");
            super::super::emit::testing::assert_fallback();
            return;
        }
        let mut t = Tally::default();
        for seed in 0..40u64 {
            let words = program(&mut Rng::new((0xF05E + seed) << 1), 10);
            let budget = 40 + 20 * (seed % 8);
            case(&words, seed, 0, budget, 0, None, &mut t)
                .unwrap_or_else(|e| panic!("program {seed}: {e}"));
        }
        println!("kind sweep: {t:?}");
        for kind in KINDS {
            assert!(
                t.kinds.contains(&kind),
                "kind {kind} never ran in a native trace: {t:?}"
            );
        }
        assert!(
            t.native_slow_exits > 0,
            "the multiplies were stepped: {t:?}"
        );
    }

    #[test]
    fn every_budget_that_ends_inside_a_native_trace_of_these_kinds_agrees() {
        if !host_runs_native() {
            return;
        }
        let mut t = Tally::default();
        for seed in 0..3u64 {
            let words = program(&mut Rng::new((0xB0D6 + seed) << 1), 6);
            for budget in 1..=40 {
                case(&words, seed, 0, budget, 0, None, &mut t)
                    .unwrap_or_else(|e| panic!("program {seed} budget {budget}: {e}"));
            }
        }
        assert!(t.native_enters > 100, "{t:?}");
    }
}
