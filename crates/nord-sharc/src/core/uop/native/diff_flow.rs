//! Inline `NOP`, jumps and the loop tail against the interpreter (`inline_flow.rs`, `block.rs`).
//!
//! OWNER: W5-NMOVE (test build only). The programs are shapes: conditional jumps over a few
//! instructions with every supported condition code, jumps that fall through, jumps inside `DO`
//! loops (the quiet test fails, the handler takes over), delayed branches (pending set), calls,
//! and ALU/move instructions between them, run in slices that end inside blocks, with
//! interrupts at random cycles and a stop pc, so the exits (`Jump`, `Slow` after a lowered room,
//! the deopt) all happen.
use super::diff::{cases, collect_cases, run_case, Case, Outcome};
use super::mutant::NMutant;
use super::{FAM_FIXED, FAM_FLOW, FAM_MOVE};
use crate::core::uop::exec::h_flow::enc;
use crate::core::uop::verify::gen::{Rng, CODE_PC};
use crate::core::Core;

/// Condition codes the inline jump takes, plus a few it declines.
const CONDS: [u8; 22] = [
    31, 31, 0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 16, 17, 18, 19, 20, 21, 22, 23, 24, 9,
];

/// The flags are random, so that both outcomes of every condition occur.
fn flags(c: &mut Core, rng: &mut Rng) {
    (c.flags.az, c.flags.an, c.flags.av, c.flags.ac) = (
        rng.below(2) == 1,
        rng.below(2) == 1,
        rng.below(2) == 1,
        rng.below(2) == 1,
    );
    (c.flags.sv, c.flags.sz, c.flags.tf) =
        (rng.below(2) == 1, rng.below(2) == 1, rng.below(2) == 1);
    c.sys.astat_extra[0] = rng.next_u32() & 0x7FFF_FFFF;
    if rng.below(3) == 0 {
        c.mode1 |= crate::core::float::MODE1_ALUSAT;
    }
}

/// `n` NOPs.
fn nops(n: usize) -> Vec<u16> {
    vec![0x0001; n]
}

/// A shape: a conditional jump over `skip` NOPs, then more NOPs; optionally wrapped in a loop.
fn jump_shape(rng: &mut Rng) -> Vec<u16> {
    let skip = rng.below(4);
    let cond = CONDS[rng.below(CONDS.len() as u32) as usize];
    let mut p = nops(rng.below(3) as usize);
    let at = CODE_PC + p.len() as u32;
    // `jump` is 3 parcels: the target is after the jump and `skip` NOPs
    p.extend(enc::jump(cond, at + 3 + skip, false, false));
    p.extend(nops(skip as usize + 2));
    match rng.below(4) {
        0 => {
            // the jump is the last instruction of a loop body of 3 passes (`DO ... UNTIL LCE`
            // ends at DO.pc + end_off): its target is the fall-through pc or one NOP further
            let k = rng.below(3);
            let jump_at = CODE_PC + 3 + k;
            let target = jump_at + 3 + rng.below(2);
            let mut q = enc::do_count(3, 3 + k);
            q.extend(nops(k as usize));
            q.extend(enc::jump(cond, target, false, false));
            q.extend(nops(4));
            q
        }
        1 => {
            // a delayed jump with two slots
            let at = CODE_PC;
            let mut q = enc::jump(cond, at + 3 + 2 + 2, false, true);
            q.extend(nops(5));
            q
        }
        _ => p,
    }
}

fn run(n: u32, seed0: u64, families: u32, m: Option<NMutant>, with_irq: bool) -> Vec<Outcome> {
    collect_cases(
        (0..n).map(|k| {
            let seed = seed0 + u64::from(k);
            let mut rng = Rng::new(seed);
            let p = jump_shape(&mut rng);
            let steps = p.len() as u64 + 4;
            let mut c = Case::new(p, seed, rng.below(2) == 1, families, steps).sliced(steps, 5);
            c.prep = Some(flags);
            c.mutant = m;
            if with_irq {
                c.irq = vec![(8 + u64::from(rng.below(12)), 8)];
                c.prep = Some(flags);
            }
            run_case(&c)
        }),
        m.is_some(),
    )
}

#[test]
fn jumps_over_nops_in_every_condition_equal_the_interpreter() {
    let outs = run(cases(300), 0xC10_0000, FAM_FLOW, None, false);
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
    assert!(outs.iter().map(|o| o.native.inline_uops).sum::<u64>() > 0);
    // the quiet test failed in the loop and delay shapes: the handler ran the jump
    assert!(outs.iter().map(|o| o.native.fallbacks).sum::<u64>() > 0);
    assert!(outs.iter().map(|o| o.native.helper_calls).sum::<u64>() > 0);
}

#[test]
fn all_families_together_with_interrupts_equal_the_interpreter() {
    let outs = run(
        cases(200),
        0xC20_0000,
        FAM_FLOW | FAM_MOVE | FAM_FIXED,
        None,
        true,
    );
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
}

#[test]
fn every_flow_mutant_is_caught() {
    for m in [
        NMutant::JumpTarget,
        NMutant::JumpIgnoresLoop,
        NMutant::CondInverted,
    ] {
        let outs = run(600, 0xC30_0000, FAM_FLOW, Some(m), false);
        assert!(
            outs.iter().any(|o| o.diff.is_some()),
            "{m:?} was not caught"
        );
    }
}
