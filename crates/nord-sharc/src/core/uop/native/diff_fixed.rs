//! The inline fixed-point ALU against the interpreter (`inline_fixed.rs`).
//!
//! OWNER: W5-NMOVE (test build only). Programs are drawn from the census instructions whose
//! translation holds one of the inline opcodes, on random states with the hidden state filled
//! (sticky bits, ASTAT extras, stale float extensions, MODE1 ALUSAT), PEy on and off, in slices
//! that end inside blocks.
use super::diff::{cases, collect_cases, run_case, Case, Outcome};
use super::inline_fixed::INLINE_OPS;
use super::mutant::NMutant;
use super::sieve::pool;
use super::{FAM_FIXED, FAM_MOVE};
use crate::core::uop::exec::h_fixed::kinds::word;
use crate::core::uop::types::UopKind;
use crate::core::uop::verify::gen::CODE_PC;
use crate::core::uop::verify::gen::{
    fill_astat_extra, fill_fifo, fill_stale_ext, fill_sticky, Rng,
};
use crate::core::Core;

/// The hidden state of a fixed-point case.
pub(super) fn hidden(c: &mut Core, rng: &mut Rng) {
    fill_sticky(c, rng);
    fill_astat_extra(c, rng);
    fill_fifo(c, rng);
    fill_stale_ext(c, rng);
    if rng.below(3) == 0 {
        c.mode1 |= crate::core::float::MODE1_ALUSAT;
    }
}

/// `IF cond <compute c>` (T2a): condition code in bits 5..1 of the first parcel, the 23-bit
/// compute field in bits 22..0 of the word. The same encoding `h_fixed/fixture.rs` uses
/// (`t2a`, VERIFIED there by `the_encoders_decode_as_intended`).
fn t2a(cond: u8, c: u32) -> Vec<u16> {
    vec![0x0100 | u16::from(cond) << 1, (c >> 16) as u16, c as u16]
}

/// Unconditional compute (T2b, 32 bits), as `h_fixed/fixture.rs::t2b`.
fn t2b(c: u32) -> Vec<u16> {
    vec![0x0180 | (c >> 16) as u16, c as u16]
}

/// A register number, the low ones often so the operands alias.
fn reg(rng: &mut Rng) -> u8 {
    if rng.below(2) == 0 {
        rng.below(4) as u8
    } else {
        rng.below(16) as u8
    }
}

/// One fixed ALU instruction of opcode `op`: TRUE, unconditional or a random condition code.
pub(super) fn alu_insn(rng: &mut Rng, op: u8) -> Vec<u16> {
    let c = word(op, reg(rng), reg(rng), reg(rng));
    match rng.below(10) {
        0..=3 => t2a(31, c),
        4 | 5 => t2b(c),
        _ => t2a(rng.below(31) as u8, c),
    }
}

/// `n` cases of up to `len` instructions each drawn by `draw`, run in slices that end inside
/// blocks.
fn run_cases(
    draw: &dyn Fn(&mut Rng) -> Vec<u16>,
    seed0: u64,
    n: u32,
    len: u32,
    families: u32,
    m: Option<NMutant>,
) -> Vec<Outcome> {
    collect_cases(
        (0..n).map(|k| {
            let seed = seed0 + u64::from(k);
            let mut rng = Rng::new(seed);
            let count = 1 + rng.below(len) as usize;
            let p: Vec<u16> = (0..count).flat_map(|_| draw(&mut rng)).collect();
            let steps = count as u64 + 2;
            let mut c = Case::new(p, seed, rng.below(2) == 1, families, steps).sliced(steps, 4);
            c.prep = Some(hidden);
            c.mutant = m;
            run_case(&c)
        }),
        m.is_some(),
    )
}

/// Programs of any inline opcode.
pub(super) fn any_alu(rng: &mut Rng) -> Vec<u16> {
    let op = INLINE_OPS[rng.below(INLINE_OPS.len() as u32) as usize];
    alu_insn(rng, op)
}

#[test]
fn every_inline_opcode_lowers_to_its_own_fast_kind() {
    // the encoder and the lowering agree: a program of op `op` lowers to a uop of kind 0x200 + op
    for op in INLINE_OPS {
        let mut rng = Rng::new(u64::from(op));
        let p = t2a(31, word(op, 3, 1, 2));
        let _ = &mut rng;
        let mut c = crate::core::uop::verify::gen::core_with_code(&p);
        c.enable_uop(Default::default(), &[(CODE_PC, CODE_PC + p.len() as u32)])
            .unwrap();
        let kinds: Vec<u16> = c
            .uop
            .as_deref()
            .unwrap()
            .arena
            .iter()
            .map(|u| u.h)
            .collect();
        assert!(
            kinds.contains(&UopKind::xalu(op).0),
            "op {op:#x}: {kinds:x?}"
        );
    }
}

#[test]
fn each_inline_alu_op_equals_the_interpreter_with_and_without_pey() {
    for op in INLINE_OPS {
        let draw = |rng: &mut Rng| alu_insn(rng, op);
        let outs = run_cases(
            &draw,
            0xA10_0000 + u64::from(op) * 1000,
            cases(60),
            5,
            FAM_FIXED,
            None,
        );
        let inline: u64 = outs.iter().map(|o| o.native.inline_uops).sum();
        for (k, o) in outs.iter().enumerate() {
            assert_eq!(o.diff, None, "op {op:#x} case {k}");
        }
        assert!(inline > 0, "op {op:#x}: nothing ran inline");
    }
}

#[test]
fn mixed_alu_programs_equal_the_interpreter_and_reach_the_sticky_bail() {
    let outs = run_cases(&any_alu, 0xA20_0000, cases(300), 6, FAM_FIXED, None);
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
    let (inline, fallbacks) = (
        outs.iter().map(|o| o.native.inline_uops).sum::<u64>(),
        outs.iter().map(|o| o.native.fallbacks).sum::<u64>(),
    );
    assert!(inline > 0);
    assert!(
        fallbacks > 0,
        "no overflow reached the sticky bail fallback"
    );
}

#[test]
fn the_other_families_stay_calls_when_only_the_fixed_family_is_on() {
    let p = pool(|k| UopKind(k).family() == Some(crate::core::uop::types::KindFamily::Move));
    let draw = |rng: &mut Rng| p[rng.below(p.len() as u32) as usize].to_vec();
    let outs = run_cases(&draw, 0xA30_0000, 20, 4, FAM_FIXED, None);
    assert!(outs.iter().all(|o| o.diff.is_none()));
    assert!(
        outs.iter().all(|o| o.native.inline_uops == 0),
        "moves are not in FAM_FIXED"
    );
    let _ = FAM_MOVE;
}

/// Each planted fault of the ALU is found by the comparison within the case budget.
#[test]
fn every_alu_mutant_is_caught() {
    for m in [
        NMutant::AluCarry,
        NMutant::AluKeepsAf,
        NMutant::AluNoFxClear,
        NMutant::AluSkipsBail,
    ] {
        let outs = run_cases(&any_alu, 0xA40_0000, 400, 6, FAM_FIXED, Some(m));
        assert!(
            outs.iter().any(|o| o.diff.is_some()),
            "{m:?} was not caught in {} cases",
            outs.len()
        );
    }
}
