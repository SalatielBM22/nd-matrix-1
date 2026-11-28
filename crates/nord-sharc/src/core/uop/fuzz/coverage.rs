//! Does the fuzz run every uop kind? One sweep of each program shape, the per-kind counts summed
//! (`kinds`), and the verdict of `kinds::unexercised` on the kinds the engine registers.
//!
//! OWNER: W3-FUZZ. A kind that no generator produces is a handler no differential test has run,
//! whatever the other sweeps say. The sweeps here draw the shapes of `straight`, `control`,
//! `events` and `smc` at the CI bound; a run with `NS4_FUZZ_CASES` raised draws more of each.
use super::driver::{sweep, Totals};
use super::kinds::{self, unexercised};
use super::knobs::rng_for;
use super::scenario::{run, Irq, Scenario};
use super::shapes::{cb_insn, control, loops, straight, vary_cfg, ALL, REGS};
use super::sieve::{pools, Fam};
use super::state::Prep;
use crate::core::uop::exec::h_flow::enc::{self, TRUE};
use crate::core::uop::types::KindFamily;
use crate::core::uop::types::UopKind;
use crate::core::uop::verify::gen::{Rng, CODE_PC};
use crate::core::Core;

/// Kinds the engine registers and the production lowering never emits, with the reason.
/// `FIN` is the kind of the design's "terminator that runs `finish_step`"; the translator sets
/// `UF_FIN` on the uop instead (`lower/flow/chain.rs`), so only the unit tests of `exec/h_core.rs`
/// run the handler. `NOP` is emitted only by the test lowerings (`harness::flow_only`,
/// `support::fast_lower`, which turn what their family declines into a `NOP` uop): the production
/// `lower_insn` turns an instruction no family takes into an `INTERP` uop, `NOP` included
/// (`lower/mod.rs`). VERIFIED by `grep UopKind::NOP lower/ exec/` at this commit: no production
/// use. A kind of this list that does run fails `an_excused_kind_that_runs_is_removed_from_the_list`.
const EXCUSED: [(u16, &str); 2] = [
    (
        UopKind::NOP.0,
        "emitted only by the test lowerings, never by lower_insn",
    ),
    (
        UopKind::FIN.0,
        "never emitted: the translator sets UF_FIN on the uop instead",
    ),
];

fn excused() -> Vec<u16> {
    EXCUSED.iter().map(|e| e.0).collect()
}

/// Cases per shape. ASSUMED: 60 of each keep the file near 3 s in the debug profile.
const CASES: u64 = 60;

/// Attempts per kind of [`directed`] before the kind counts as unreachable. ASSUMED: a kind that can
/// run does so within a few states (the plain one runs every kind that is not about exceptions).
const ATTEMPTS: u64 = 12;

/// One program that holds an instruction of `pool` between draws of every family.
fn holding(rng: &mut Rng, pool: &[Vec<u16>]) -> Vec<u16> {
    let head = 1 + rng.below(3) as usize;
    let mut p = straight(rng, &ALL, head);
    for _ in 0..1 + rng.below(2) {
        p.extend(&pool[rng.below(pool.len() as u32) as usize]);
    }
    p.extend(straight(rng, &ALL, 2));
    p
}

/// Extra cases per fixed-point kind with the integer edges in the registers (`Prep::int_edges`),
/// whether or not the first attempts ran the kind. ASSUMED: 6 reach ALUSAT on and off and a wrap
/// for the common ALU kinds; the full directed sweep takes 6, a sweep restricted to some kinds
/// ([`FOCUSED_EDGE_ATTEMPTS`]) more.
const EDGE_ATTEMPTS: u64 = 6;

/// Edge attempts per kind when `directed_with` is restricted to some kinds (the seeded bugs of
/// `edges.rs`). EMPIRICAL: a rounding tie of the average (odd sum, even half, `IF TRUE`) is in
/// about 1 case in 10; 64 attempts find it with a probability above 99.8 percent.
pub(super) const FOCUSED_EDGE_ATTEMPTS: u64 = 64;

/// The directed sweep: for each kind the pools hold, cases are drawn until the handler of that kind
/// ran (at most [`ATTEMPTS`]); for the fixed-point kinds [`EDGE_ATTEMPTS`] more follow with the
/// integer edges in the registers. `only` restricts the sweep to those kinds (empty: all of them). `hook` is planted in the engine core of every case (a seeded
/// bug). Every case counts in the totals; the first divergence is the error.
pub(super) fn directed_with(hook: Option<fn(&mut Core)>, only: &[u16]) -> Result<Totals, String> {
    let edge_attempts = if only.is_empty() {
        EDGE_ATTEMPTS
    } else {
        FOCUSED_EDGE_ATTEMPTS
    };
    let mut rng = rng_for(105);
    let mut t = Totals::default();
    for (kind, pool) in pools()
        .by_kind
        .iter()
        .filter(|(k, _)| only.is_empty() || only.contains(k))
    {
        let fixed = UopKind(*kind).family() == Some(KindFamily::Fixed);
        // the plain attempts, until the kind ran; then the edge attempts of a fixed-point kind
        let plan = (0..ATTEMPTS)
            .map(|a| (a, false))
            .chain((0..edge_attempts).map(|a| (a, true)));
        for (attempt, edge) in plan {
            let ran = t.kinds.get(kind).is_some_and(|c| c.ran > 0);
            if (!edge && ran) || (edge && !fixed) {
                continue;
            }
            let seed = rng.next_u64();
            let p = holding(&mut rng, pool);
            let n = 6 + p.len() as u64 / 2;
            let mut s = Scenario::new("cov-by-kind", seed, p, n);
            s.hook = hook;
            let simd = rng.below(2) == 1;
            s.prep = if edge {
                Prep {
                    simd,
                    stale: true,
                    mr_edges: rng.below(2) == 0,
                    int_edges: true,
                    ..Prep::default()
                }
            } else if attempt < ATTEMPTS / 2 {
                Prep {
                    simd,
                    stale: true,
                    dag: true,
                    ..Prep::default()
                }
            } else {
                Prep::full(simd)
            };
            s.cfg = vary_cfg(&mut rng);
            let r = run(&s).expect("armed");
            if let Some(d) = &r.run.diff {
                return Err(format!("{kind:#x}: {d}\n{}", s.describe()));
            }
            t.cases += 1;
            t.edge[0] += u64::from(r.edge.saturated);
            t.edge[1] += u64::from(r.edge.wrapped);
            t.edge[2] += u64::from(r.edge.mr_spill);
            for (k, c) in &r.kinds {
                let n = t.kinds.entry(*k).or_default();
                n.ran += c.ran;
                n.bailed += c.bailed;
            }
        }
    }
    Ok(t)
}

fn directed() -> Totals {
    directed_with(None, &[]).unwrap_or_else(|e| panic!("divergence: {e}"))
}

/// The sweeps: every shape of the fuzz once, `Totals` summed.
fn run_battery() -> Totals {
    let mut all = Totals::default();
    for fams in [&[Fam::Float][..], &[Fam::Fixed], &[Fam::Move], &ALL] {
        all.add(&sweep("cov-straight", 100, CASES, |rng, seed| {
            let n = 3 + rng.below(22) as usize;
            let mut s = Scenario::new("cov", seed, straight(rng, fams, n), n as u64);
            s.prep = Prep::full(rng.below(2) == 1);
            s.cfg = vary_cfg(rng);
            s.heavy = true;
            s
        }));
    }
    // every kind the pools reach, steered: a program that holds an instruction of the kind between
    // draws of its family, retried (a plain state first, then the busiest) until the kind ran, so
    // a rare kind is run whatever the plain draws favour
    all.add(&directed());
    all.add(&sweep("cov-cb", 101, CASES, |rng, seed| {
        let n = 3 + rng.below(16) as usize;
        let p = (0..n)
            .flat_map(|_| {
                if rng.below(2) == 0 {
                    cb_insn(rng)
                } else {
                    straight(rng, &[Fam::Move], 1)
                }
            })
            .collect();
        let mut s = Scenario::new("cov-cb", seed, p, n as u64);
        s.prep = Prep {
            dag: true,
            stale: true,
            ..Prep::default()
        };
        s
    }));
    for fams in [&REGS[..], &ALL] {
        all.add(&sweep("cov-control", 102, CASES, |rng, seed| {
            let n = 6 + rng.below(14) as usize;
            let (p, starts) = control(rng, fams, n);
            let mut s = Scenario::new("cov-control", seed, p, 40 + u64::from(rng.below(120)));
            s.prep = Prep {
                stale: true,
                dag: fams.contains(&Fam::Move),
                stack: rng.below(3) as usize,
                ..Prep::default()
            };
            s.cfg = vary_cfg(rng);
            s.targets = starts;
            s.heavy = true;
            s
        }));
        all.add(&sweep("cov-loops", 103, CASES, |rng, seed| {
            let mut s = Scenario::new(
                "cov-loops",
                seed,
                loops(rng, fams),
                60 + u64::from(rng.below(100)),
            );
            s.prep = Prep {
                stale: true,
                dag: fams.contains(&Fam::Move),
                ..Prep::default()
            };
            s.cfg = vary_cfg(rng);
            s.targets = vec![CODE_PC];
            s.heavy = true;
            s
        }));
    }
    all.add(&sweep("cov-irq", 104, CASES, |rng, seed| {
        let mut p = straight(rng, &REGS, 4);
        p.extend(enc::idle(rng.below(2) == 0));
        p.extend(straight(rng, &REGS, 6));
        let mut s = Scenario::new("cov-irq", seed, p, 30);
        s.prep = Prep {
            stale: true,
            ..Prep::default()
        };
        s.cfg = vary_cfg(rng);
        s.heavy = true;
        s.log = false;
        s.irq = Some(Irq {
            at: vec![(8 + u64::from(rng.below(12)), 11)],
            isr: {
                let mut i = straight(rng, &REGS, 1);
                i.extend(enc::rts(TRUE, false, true));
                i
            },
        });
        s
    }));
    all
}

/// The battery, run once per test binary: three tests read it.
fn battery() -> &'static Totals {
    static BATTERY: std::sync::OnceLock<Totals> = std::sync::OnceLock::new();
    BATTERY.get_or_init(run_battery)
}

#[test]
fn an_excused_kind_that_runs_is_removed_from_the_list() {
    let t = battery();
    for (k, why) in EXCUSED {
        assert!(
            t.kinds.get(&k).is_none_or(|c| c.ran == 0),
            "{} ran ({why}): take it off EXCUSED",
            kinds::name(k)
        );
    }
}

#[test]
fn the_fuzz_shapes_run_every_registered_uop_kind() {
    let t = battery();
    let reg = kinds::registered();
    let missing = unexercised(&reg, &t.kinds, &excused());
    eprintln!(
        "{} of {} registered kinds ran over {} cases ({} excused); never ran: {missing:?}",
        reg.iter()
            .filter(|k| t.kinds.get(k).is_some_and(|c| c.ran > 0))
            .count(),
        reg.len(),
        t.cases,
        EXCUSED.len()
    );
    assert!(missing.is_empty(), "kinds no fuzz case ran: {missing:?}");
}

#[test]
fn a_sweep_of_one_family_leaves_the_kinds_of_the_others_unexercised() {
    // the negative control of the verdict: float programs only, so no move or fixed-point kind
    // runs and the verdict must name them
    let t = sweep("cov-float-only", 107, 10, |rng, seed| {
        let n = 3 + rng.below(8) as usize;
        let mut s = Scenario::new("cov", seed, straight(rng, &[Fam::Float], n), n as u64);
        s.prep = Prep::full(false);
        s
    });
    let missing = unexercised(&kinds::registered(), &t.kinds, &excused());
    assert!(missing.len() > 40, "{} kinds unexercised", missing.len());
    assert!(missing.iter().any(|k| k.starts_with("Move:")));
    assert!(missing.iter().any(|k| k.starts_with("Fixed:")));
    assert!(missing.iter().any(|k| k.starts_with("Flow:")));
    assert!(!missing.iter().any(|k| k.starts_with("Float:0x101")));
}
