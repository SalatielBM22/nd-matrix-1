//! The inline moves against the interpreter (`inline_move.rs`).
//!
//! OWNER: W5-NMOVE (test build only). Programs are drawn from the census instructions that lower
//! to move uops (transfers of every address mode and register class, immediate loads, the index
//! modifies), on states that put the index registers where the guards decide: inside the SRAM
//! window, on its edges (the PEy word at `addr + 1` leaves it), in translated code (a store is
//! self-modifying), in the IOP and device ranges, bit-reversed and circular DAG modes, watched
//! addresses and read watches.
use super::diff::{cases, collect_cases, run_case, Case, Outcome};
use super::mutant::NMutant;
use super::sieve::pool;
use super::{FAM_FIXED, FAM_MOVE};
use crate::core::uop::types::{KindFamily, UopKind};
use crate::core::uop::verify::gen::{fill_stale_ext, Rng, CODE_PC};
use crate::core::Core;

/// An address of the kinds a transfer meets.
fn pick_addr(rng: &mut Rng, code: bool) -> u32 {
    match rng.below(10) {
        0..=5 => 0x9_2000 + rng.below(0x400),
        6 => {
            if rng.below(2) == 0 {
                0x9_0000 - 1 + rng.below(3)
            } else {
                0xF_FFFF - rng.below(3)
            }
        }
        7 if code => CODE_PC / 2 + rng.below(8),
        7 | 8 => {
            if rng.below(2) == 0 {
                rng.below(0x1000)
            } else {
                0x2000_0000 + rng.below(0x100)
            }
        }
        _ => rng.next_u32(),
    }
}

/// The addressing state of a move case; indices may point into the program itself.
pub(super) fn dag(c: &mut Core, rng: &mut Rng) {
    dag_with(c, rng, true);
}

/// [`dag`] with every index outside the program (a long run must not overwrite its own code).
pub(super) fn dag_data(c: &mut Core, rng: &mut Rng) {
    dag_with(c, rng, false);
}

fn dag_with(c: &mut Core, rng: &mut Rng, code: bool) {
    fill_stale_ext(c, rng);
    for k in 0..16 {
        c.i[k] = pick_addr(rng, code);
        c.m[k] = [0, 1, 2, 4, u32::MAX, 0xFFFF_FFFC, rng.next_u32()][rng.below(7) as usize];
        c.l[k] = 0;
        c.b[k] = c.i[k];
        if rng.below(4) == 0 {
            c.l[k] = 4 + rng.below(28);
            c.b[k] = c.i[k].wrapping_sub(rng.below(c.l[k]));
        }
    }
    for bit in [0, 1, 22, 23, 24] {
        if rng.below(3) == 0 {
            c.mode1 |= 1 << bit;
        }
    }
    for k in 0..16 {
        for d in 0..4 {
            let a = c.i[k].wrapping_add(d);
            let _ = c.dm_write(a, rng.next_u32());
        }
    }
    if rng.below(6) == 0 {
        c.watch = c.i[rng.below(16) as usize];
        c.watch_len = 1 + rng.below(3);
    }
    c.rwatch_on = rng.below(5) == 0;
    c.rwatch = c.i[rng.below(16) as usize];
    c.rwatch_len = 1 + rng.below(3);
}

/// [`dag`] with most index registers inside the program itself: a store is self-modifying code.
pub(super) fn dag_into_code(c: &mut Core, rng: &mut Rng) {
    dag(c, rng);
    for k in 0..16 {
        if rng.below(10) < 7 {
            c.i[k] = CODE_PC / 2 + 1 + rng.below(5);
            c.l[k] = 0;
        }
    }
    c.watch_len = 0;
    c.rwatch_on = false;
}

/// [`dag`] with every index at the last word of a live circular buffer, so a positive
/// post-modify wraps.
pub(super) fn dag_wrapping(c: &mut Core, rng: &mut Rng) {
    dag_data(c, rng);
    c.mode1 |= 1 << 24;
    for k in 0..16 {
        c.l[k] = 4 + rng.below(28);
        c.b[k] = c.i[k].wrapping_sub(c.l[k] - 1);
    }
}

/// [`dag`] with the data region of the indices watched for writes and for reads.
fn dag_watched(c: &mut Core, rng: &mut Rng) {
    dag(c, rng);
    (c.watch, c.watch_len) = (0x9_2000, 0x400);
    (c.rwatch, c.rwatch_len, c.rwatch_on) = (0x9_2000, 0x400, true);
}

pub(super) fn move_kind(k: u16) -> bool {
    UopKind(k).family() == Some(KindFamily::Move)
}

fn run_cases(
    pool: &[&'static [u16]],
    seed0: u64,
    n: u32,
    len: u32,
    families: u32,
    m: Option<NMutant>,
) -> Vec<Outcome> {
    run_cases_with(pool, seed0, n, len, families, m, dag)
}

fn run_cases_with(
    pool: &[&'static [u16]],
    seed0: u64,
    n: u32,
    len: u32,
    families: u32,
    m: Option<NMutant>,
    prep: super::diff::Prep,
) -> Vec<Outcome> {
    collect_cases(
        (0..n).map(|k| {
            let seed = seed0 + u64::from(k);
            let mut rng = Rng::new(seed);
            let count = 1 + rng.below(len) as usize;
            let p = crate::core::uop::verify::gen::random_program_from(&mut rng, pool, count);
            let steps = count as u64 + 2;
            let mut c = Case::new(p, seed, rng.below(2) == 1, families, steps).sliced(steps, 4);
            c.prep = Some(prep);
            c.mutant = m;
            run_case(&c)
        }),
        m.is_some(),
    )
}

#[test]
fn moves_equal_the_interpreter_in_every_address_mode_and_register_class() {
    let p = pool(move_kind);
    assert!(p.len() > 20);
    let outs = run_cases(&p, 0xB10_0000, cases(400), 6, FAM_MOVE, None);
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
    let inline: u64 = outs.iter().map(|o| o.native.inline_uops).sum();
    let fallbacks: u64 = outs.iter().map(|o| o.native.fallbacks).sum();
    assert!(inline > 0, "nothing ran inline");
    assert!(
        fallbacks > 0,
        "no guard ever failed: the states do not reach the slow paths"
    );
}

#[test]
fn moves_and_fixed_alu_together_equal_the_interpreter() {
    let mut p = pool(move_kind);
    p.extend(pool(|k| UopKind(k).family() == Some(KindFamily::Fixed)));
    let outs = run_cases(&p, 0xB20_0000, cases(300), 8, FAM_MOVE | FAM_FIXED, None);
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
    assert!(outs.iter().map(|o| o.native.inline_uops).sum::<u64>() > 0);
}

#[test]
fn every_move_mutant_is_caught() {
    let p = pool(move_kind);
    for m in [
        NMutant::LoadWrongTwin,
        NMutant::StoreSkipsCodeGuard,
        NMutant::StoreSkipsWatch,
        NMutant::LoadSkipsRwatch,
        NMutant::PostModifyIgnoresCircular,
    ] {
        let prep = match m {
            NMutant::StoreSkipsCodeGuard => dag_into_code,
            NMutant::StoreSkipsWatch | NMutant::LoadSkipsRwatch => dag_watched,
            NMutant::PostModifyIgnoresCircular => dag_wrapping,
            _ => dag,
        };
        let outs = run_cases_with(&p, 0xB30_0000, 600, 6, FAM_MOVE, Some(m), prep);
        assert!(
            outs.iter().any(|o| o.diff.is_some()),
            "{m:?} was not caught in {} cases",
            outs.len()
        );
    }
}
