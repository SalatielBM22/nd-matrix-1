//! Differentials of the fused kinds (a move with a compute in parallel, `fused.rs`): random type
//! 3a, 4a and 5a instructions with random compute fields are lowered by `MoveFamily`, run through
//! the real handler table and compared with `Core::step` on the same state (`support::run`), in
//! scalar and SIMD mode. A test shows what it exercised (fused kinds, compute families, exits), so
//! one that stopped reaching its target fails instead of passing empty.
//!
//! OWNER: W2-DRIVE (perf round 1), test build only.
use super::gen::rand_with_compute;
use super::layout::{fused_compute_kind, fused_of, FUSED_REG_MOVE, FUSED_REG_SWAP};
use super::support::{build, lower, run, Run};
use crate::core::uop::hot::UopHot;
use crate::core::uop::types::{
    Exit, KindFamily, Uop, UopCtx, UopKind, UF_CB, UF_FIN, UF_LAST, UF_SIMD,
};
use crate::core::uop::verify::compare::{exact_diff, ExactDiff};
use crate::core::uop::verify::gen::Rng;
use crate::core::Core;
use std::collections::BTreeSet;

/// A compute field of the forms the compute families take, or a random one (the lowering then
/// declines most of them, which is part of what the test shows).
fn compute(rng: &mut Rng) -> u32 {
    let (n, x, y) = (rng.below(16), rng.below(16), rng.below(16));
    let regs = n << 8 | x << 4 | y;
    const FLOAT: [u32; 17] = [
        0x81, 0x82, 0x89, 0x8A, 0xA1, 0xA2, 0xB0, 0xE0, 0xE1, 0xE2, 0xE3, 0xC4, 0xC5, 0xD8, 0xD9,
        0xDA, 0xA5,
    ];
    match rng.below(10) {
        0..=2 => FLOAT[rng.below(FLOAT.len() as u32) as usize] << 12 | regs,
        3 | 4 => 1 << 20 | 0x30 << 12 | regs, // float multiply
        5 => rng.below(0x80) << 12 | regs,    // fixed ALU
        6 => 1 << 20 | rng.below(0x80) << 12 | regs, // fixed multiplier
        7 => 2 << 20 | rng.below(0x80) << 12 | regs, // shifter
        8 => 1 << 22 | rng.next_u32() & 0x3F_FFFF, // multifunction
        _ => rng.next_u32() & 0x7F_FFFF,
    }
}

/// Runs `cases` random instructions; returns the fused kinds, the compute kinds and the exits.
fn sweep(seed: u64, cases: u64) -> (BTreeSet<u16>, BTreeSet<u16>, BTreeSet<u32>, u64) {
    let mut rng = Rng::new(seed);
    let (mut kinds, mut computes, mut exits, mut taken) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), 0);
    for k in 0..cases {
        let c = compute(&mut rng);
        let p = rand_with_compute(&mut rng, c);
        let simd = k % 2 == 1;
        let r: Run = run(&p, seed + k, simd, false, &|_| {});
        assert_eq!(
            r.diff,
            None,
            "{p:x?} compute {c:#x} simd {simd} seed {}",
            seed + k
        );
        if r.taken {
            let u = r.uops[0];
            if fused_of(UopKind(u.h)).is_none() && u.h >= UopKind::MOVE_BASE + 0x40 {
                taken += 1;
                kinds.insert(u.h);
                computes.insert(fused_compute_kind(u.a));
                assert_eq!(u.flags & UF_SIMD != 0, simd);
            }
            exits.extend(r.exit.map(|e| e as u32));
        }
    }
    (kinds, computes, exits, taken)
}

#[test]
fn every_fused_kind_equals_the_interpreter_with_every_compute_family() {
    let (kinds, computes, exits, taken) = sweep(0xF0_5ED_001, 3000);
    assert!(taken > 600, "{taken} fused uops ran");
    // 16 transfer kinds a compute can reach, the move and the swap
    assert!(kinds.len() >= 14, "{} fused kinds: {kinds:x?}", kinds.len());
    assert!(kinds.contains(&FUSED_REG_MOVE.0) && kinds.contains(&FUSED_REG_SWAP.0));
    let fam = |f| computes.iter().any(|k| UopKind(*k).family() == Some(f));
    assert!(
        fam(KindFamily::Float) && fam(KindFamily::Fixed),
        "compute kinds seen: {computes:x?}"
    );
    assert!(
        computes.len() >= 12,
        "{} compute kinds: {computes:x?}",
        computes.len()
    );
    assert!(exits.contains(&(Exit::Ok as u32)), "{exits:?}");
}

#[test]
fn a_move_with_a_compute_the_families_do_not_take_stays_with_the_interpreter() {
    let mut rng = Rng::new(9);
    let mut declined = 0;
    for k in 0..600 {
        // opcode 0x03 of the fixed ALU does not exist: no family takes it
        let p = rand_with_compute(&mut rng, 0x03 << 12 | 3 << 8);
        let r = run(&p, 40_000 + k, false, false, &|_| {});
        assert_eq!(r.diff, None);
        declined += u32::from(!r.taken);
    }
    assert_eq!(declined, 600);
}

/// One case with a successor: the fused uop is followed by a second uop (the next instruction), so
/// an arithmetic exception of the compute may hand over with `Jump` to its pc. The first uop runs
/// alone and the state is compared with one `Core::step`. `None` when nothing was lowered or the
/// uop bailed (a bail changes nothing: `support::run` proves that on the single-uop form).
fn run_with_successor(
    parcels: &[u16],
    seed: u64,
    simd: bool,
    fin: bool,
) -> Option<(Exit, Option<ExactDiff>, bool)> {
    let make = || build(parcels, seed, simd);
    let (mut want, mut got) = (make(), make());
    want.step().ok()?;
    let (lowered, insn) = lower(&mut got, simd);
    let mut uops = lowered?;
    assert_eq!(uops.len(), 1, "one uop for one instruction");
    // the uop is not the last of its block now: no `UF_LAST`
    uops.push(Uop::new(UopKind::NOP, 1, insn.next_pc, 0, 0));
    if fin {
        // a delay slot or a loop end: the dispatch loop owes the uop `finish_step`
        uops[0].flags |= UF_FIN;
    }
    let base = got.steps;
    let due = got.irq.due;
    let table = UopHot::handler_table();
    let mut ctx = UopCtx::new(&mut got as *mut Core, base, 1000);
    // SAFETY: `uops` holds the uop and its successor, the pointer comes from the slice
    let r = unsafe { table[usize::from(uops[0].h)](&mut ctx, uops.as_ptr()) };
    let exit = Exit::from_u32(r).expect("an exit");
    let pc = match exit {
        Exit::Jump => ctx.next_pc,
        Exit::Ok => {
            // the dispatch loop owes a `UF_CB` uop the wrap latch after an `Ok` (a `Jump` made it)
            if uops[0].flags & UF_CB != 0 && got.cb_wrap.get() != 0 {
                got.latch_cb_overflow();
            }
            insn.next_pc
        }
        other => return Some((other, None, false)),
    };
    got.pc = if fin && exit == Exit::Ok {
        got.finish_step(uops[0].pc, insn.insn.kind, insn.next_pc)
    } else {
        pc
    };
    got.steps = base + 1;
    let poked = got.irq.due != due;
    Some((exit, exact_diff(&want, &got), poked))
}

#[test]
fn an_arithmetic_exception_in_the_compute_hands_over_with_a_jump_to_the_next_uop() {
    let mut rng = Rng::new(0xEA_5E_ED);
    let (mut jumps, mut oks) = (0, 0);
    for k in 0..4000 {
        // float adds, multiplies and conversions on edge values raise the sticky bits often
        let c = match rng.below(3) {
            0 => 1 << 20 | 0x30 << 12,
            1 => 0x81 << 12,
            _ => 0x91 << 12,
        } | rng.below(16) << 8
            | rng.below(16) << 4
            | rng.below(16);
        let p = rand_with_compute(&mut rng, c);
        let Some((exit, diff, _)) = run_with_successor(&p, 90_000 + k, k % 2 == 1, false) else {
            continue;
        };
        assert_eq!(
            diff,
            None,
            "{p:x?} compute {c:#x} seed {} exit {exit:?} simd {}",
            90_000 + k,
            k % 2 == 1
        );
        match exit {
            Exit::Jump => jumps += 1,
            Exit::Ok => oks += 1,
            _ => {}
        }
    }
    assert!(jumps > 20, "{jumps} jumps: the exception path ran");
    assert!(oks > 200, "{oks} plain completions");
}

#[test]
fn a_fused_uop_allocates_nothing_not_even_on_its_first_call() {
    use crate::core::uop::verify::count_alloc::allocs_in;
    // fused uops of three shapes: load, store and register move, each with a float compute
    let mut rng = Rng::new(0xA110C);
    let table = UopHot::handler_table(); // building the table allocates (and publishes the compute table)
    let mut seen = BTreeSet::new();
    for k in 0..400 {
        let p = rand_with_compute(&mut rng, 0x81 << 12 | 3 << 8 | 1 << 4 | 2);
        let mut c = build(&p, 60_000 + k, k % 2 == 0);
        let (lowered, _) = lower(&mut c, k % 2 == 0);
        let Some(mut uops) = lowered else { continue };
        uops[0].flags |= UF_LAST;
        let mut ctx = UopCtx::new(&mut c as *mut Core, c.steps, 100);
        // SAFETY: the uop slice and the core outlive the call
        let (r, n) =
            allocs_in(|| unsafe { table[usize::from(uops[0].h)](&mut ctx, uops.as_ptr()) });
        assert!(r <= Exit::Slow as u32);
        assert_eq!(n, 0, "kind {:#x} allocated", uops[0].h);
        seen.insert(uops[0].h);
    }
    assert!(seen.len() >= 6, "{} fused kinds ran: {seen:x?}", seen.len());
}

#[test]
fn a_fused_uop_that_owes_finish_step_never_hands_over_and_equals_the_interpreter() {
    // the uop is not the last of its block and carries `UF_FIN` (a delay slot followed by another
    // uop): after an arithmetic exception that poked `irq.due` it must return `Ok`, never `Jump`,
    // because the dispatch loop skips `finish_step` after a `Jump`. The lowering keeps such a uop
    // out of the first delay slot (`the_first_delay_slot_keeps_a_move_with_a_compute_in_the_interpreter`);
    // this is the handler's side of the same rule.
    let mut rng = Rng::new(0xF1_71);
    let (mut poked, mut oks) = (0, 0);
    for k in 0..4000 {
        let c = match rng.below(3) {
            0 => 1 << 20 | 0x30 << 12,
            1 => 0x81 << 12,
            _ => 0x91 << 12,
        } | rng.below(16) << 8
            | rng.below(16) << 4
            | rng.below(16);
        let p = rand_with_compute(&mut rng, c);
        let Some((exit, diff, was_poked)) = run_with_successor(&p, 120_000 + k, k % 2 == 1, true)
        else {
            continue;
        };
        assert_eq!(
            diff,
            None,
            "{p:x?} compute {c:#x} seed {} exit {exit:?}",
            120_000 + k
        );
        assert_ne!(
            exit,
            Exit::Jump,
            "{p:x?}: a uop that owes finish_step handed over"
        );
        oks += u32::from(exit == Exit::Ok);
        poked += u32::from(was_poked);
    }
    assert!(
        poked > 20,
        "{poked} cases moved irq.due: the exception path ran"
    );
    assert!(oks > 200, "{oks} completions");
}
