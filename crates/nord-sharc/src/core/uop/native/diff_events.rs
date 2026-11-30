//! Interrupts and stop pcs across native blocks (`block.rs`, `enter.rs`).
//!
//! OWNER: W4-NCORE (test build only). Programs of fixed ALU, move and jump instructions run on
//! the three cores with interrupts scheduled at random cycles (the deadline moves the room of a
//! block entered before it, and the first uop that no longer fits exits `Slow` in front of itself
//! so the interpreter prologue serves the interrupt at its own step), and with the pass stop pc
//! on an instruction boundary inside the program (the chain returns there, so a block is cut
//! at it). Every slice end is also a budget expiry.
use super::diff::{cases, run_case, Case, Outcome};
use super::diff_fixed::{any_alu, hidden};
use super::diff_move::{dag_data, move_kind};
use super::sieve::pool;
use super::{FAM_FIXED, FAM_FLOW, FAM_MOVE};
use crate::core::uop::verify::gen::{Rng, CODE_PC};
use crate::core::Core;

fn prep(c: &mut Core, rng: &mut Rng) {
    dag_data(c, rng);
    hidden(c, rng);
}

/// A program of `count` instructions mixing the families, and the pc of each instruction start.
fn mixed(rng: &mut Rng, moves: &[&'static [u16]], count: usize) -> (Vec<u16>, Vec<u32>) {
    let (mut p, mut starts) = (Vec::new(), Vec::new());
    for _ in 0..count {
        starts.push(CODE_PC + p.len() as u32);
        match rng.below(8) {
            0..=3 => p.extend(any_alu(rng)),
            4..=6 => p.extend_from_slice(moves[rng.below(moves.len() as u32) as usize]),
            _ => p.push(0x0001),
        }
    }
    // loop back to the start, so the program runs again and again and an interrupt falls in a
    // different place of the block on every pass
    p.extend(crate::core::uop::exec::h_flow::enc::jump(
        31, CODE_PC, false, false,
    ));
    (p, starts)
}

fn run(n: u32, seed0: u64, irq: bool, stop: bool) -> Vec<Outcome> {
    let moves = pool(move_kind);
    (0..n)
        .map(|k| {
            let seed = seed0 + u64::from(k);
            let mut rng = Rng::new(seed);
            let count = 6 + rng.below(8) as usize;
            let (p, starts) = mixed(&mut rng, &moves, count);
            let steps = 4 * count as u64 + 20;
            let mut c = Case::new(
                p,
                seed,
                rng.below(2) == 1,
                FAM_FIXED | FAM_MOVE | FAM_FLOW,
                steps,
            )
            .sliced(steps, 9);
            c.prep = Some(prep);
            if irq {
                c.irq = vec![(8 + u64::from(rng.below(10)), 4 + rng.below(13) as u8)];
            }
            if stop {
                c.stop_pc = Some(starts[1 + rng.below(count as u32 - 1) as usize]);
            }
            run_case(&c)
        })
        .collect()
}

#[test]
fn interrupts_at_random_cycles_equal_the_interpreter() {
    let outs = run(cases(300), 0xD10_0000, true, false);
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
    assert!(outs.iter().map(|o| o.native.inline_uops).sum::<u64>() > 0);
}

#[test]
fn a_stop_pc_inside_the_program_equals_the_interpreter() {
    let outs = run(cases(300), 0xD20_0000, false, true);
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
    assert!(outs.iter().map(|o| o.native.entries).sum::<u64>() > 0);
}

#[test]
fn interrupts_and_a_stop_pc_together_equal_the_interpreter() {
    let outs = run(cases(300), 0xD30_0000, true, true);
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
    assert!(outs.iter().any(|o| o.exercised()));
}
