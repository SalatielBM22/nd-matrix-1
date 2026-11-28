//! The integer edges of the fixed-point unit: saturation boundaries with ALUSAT on and off, wrap,
//! rounding ties of the average, multiplier results at and past the 64-bit window of MRF and MRB.
//!
//! OWNER: W3-FUZZ. The registers of the other sweeps hold float edges (`fill_state`), which are
//! almost never the integer ones: two negative operands large enough to overflow on an add, with
//! ALUSAT set, come up in a fraction of a percent of the draws. A seeded bug of that kind
//! (`seeded.rs`) passed the fuzz, `verify` and the firmware lockstep (review of
//! ymatrix1/nd-matrix-1#719). These sweeps put `INT_EDGES` into the data registers
//! (`Prep::int_edges`), set ALUSAT by a coin, put programs of the kinds in question first
//! (`Pools::by_kind`), and each seeded bug must be found by them, by the per-kind directed sweep of
//! `coverage.rs` and, as a control, is not required of the older generators.
//!
//! The engine bails to `Core::step` for every fixed-point overflow that sets a sticky bit (the
//! saturated value itself is the interpreter's), so what these sweeps can show is the decision
//! around the edge: a bail that is missing, a tie that rounds wrong, a spill that is cut.
use super::driver::{sweep, Totals};
use super::knobs::{cases, rng_for};
use super::scenario::{run, Scenario};
use super::seeded::{hook, Bug};
use super::shapes::{straight, vary_cfg};
use super::sieve::{pools, Fam};
use super::state::Prep;
use crate::core::uop::verify::gen::Rng;

/// Cases per test at the CI bound. ASSUMED: 60 keep the file near 2 s in the debug profile.
const CASES: u64 = 100;

/// A start state with the integer edges; the sticky bits stay clear, so a sticky bit at the end
/// was set by the run (`Edge::of`). MR at its edges half of the time.
fn edge_prep(rng: &mut Rng) -> Prep {
    Prep {
        simd: rng.below(2) == 1,
        stale: true,
        mr_edges: rng.below(2) == 0,
        int_edges: true,
        ..Prep::default()
    }
}

/// A fixed-point program of 6 to 17 instructions with one or two of `kinds` in it (any fixed-point
/// instruction when `kinds` is empty).
fn program(rng: &mut Rng, kinds: &[u16]) -> Vec<u16> {
    let head = 1 + rng.below(3) as usize;
    let mut p = straight(rng, &[Fam::Fixed], head);
    if !kinds.is_empty() {
        for _ in 0..1 + rng.below(2) {
            let k = kinds[rng.below(kinds.len() as u32) as usize];
            let pool = &pools().by_kind[&k];
            p.extend(&pool[rng.below(pool.len() as u32) as usize]);
        }
    }
    let tail = 3 + rng.below(8) as usize;
    p.extend(straight(rng, &[Fam::Fixed], tail));
    p
}

/// One edge case of `kinds`, with `bug` planted when given.
fn case(rng: &mut Rng, seed: u64, kinds: &[u16], bug: Option<Bug>) -> Scenario {
    let p = program(rng, kinds);
    let n = p.len() as u64 / 2 + 4;
    let mut s = Scenario::new("edges", seed, p, n);
    s.prep = edge_prep(rng);
    s.cfg = vary_cfg(rng);
    s.hook = bug.map(hook);
    s
}

#[test]
fn fixed_point_programs_at_the_integer_edges_equal_the_interpreter_and_reach_them() {
    // programs that hold the kinds the edges matter for: add, subtract, average, multiplier
    let kinds: Vec<u16> = Bug::ALL.iter().flat_map(|b| b.kinds().to_vec()).collect();
    let t: Totals = sweep("edges", 110, CASES, |rng, seed| {
        case(rng, seed, &kinds, None)
    });
    let [sat, wrap, spill] = t.edge;
    eprintln!(
        "edges: {sat} saturated, {wrap} wrapped, {spill} multiplier spills of {} cases",
        t.cases
    );
    // the evidence that the sweep reaches the places: each outcome in a twentieth of the cases
    for (name, n) in [
        ("ALUSAT saturation", sat),
        ("wrap", wrap),
        ("MR spill", spill),
    ] {
        assert!(
            n * 20 >= t.cases,
            "{name} in only {n} of {} cases: {t:?}",
            t.cases
        );
    }
}

#[test]
fn every_seeded_bug_is_found_by_the_edge_sweep() {
    let mut rng = rng_for(111);
    for bug in Bug::ALL {
        let mut found = None;
        for n in 0..cases(CASES) {
            let seed = rng.next_u64();
            let s = case(&mut rng, seed, bug.kinds(), Some(bug));
            if let Some(d) = run(&s).unwrap().run.diff {
                found = Some((n, d.field));
                break;
            }
        }
        let (n, field) =
            found.unwrap_or_else(|| panic!("{bug:?} survived {} edge cases", cases(CASES)));
        eprintln!("{bug:?}: found by case {n} as `{field}`");
        assert!(bug.fields().contains(&field), "{bug:?} showed as {field}");
    }
}

#[test]
fn a_seed_free_run_of_the_same_programs_passes_so_the_bugs_alone_are_the_difference() {
    // the control of the test above: the same generator without a planted bug finds nothing
    let mut rng = rng_for(111);
    for bug in Bug::ALL {
        for _ in 0..cases(CASES) {
            let seed = rng.next_u64();
            let s = case(&mut rng, seed, bug.kinds(), None);
            let r = run(&s).unwrap();
            assert_eq!(r.run.diff, None, "{bug:?}\n{}", s.describe());
        }
    }
}

#[test]
fn every_seeded_bug_is_found_by_the_per_kind_directed_sweep() {
    use super::coverage::directed_with;
    assert!(
        directed_with(None, &[]).is_ok(),
        "the directed sweep is clean without a bug"
    );
    for bug in Bug::ALL {
        let e = directed_with(Some(hook(bug)), bug.kinds())
            .expect_err(&format!("{bug:?} survived the directed sweep"));
        // the case is named by the kind it was drawn for; its program also holds other fixed-point
        // instructions, so the bug can show in a case of another kind: the field is what counts
        let field = e
            .split_once(": ")
            .map(|(_, d)| d.split(':').next().unwrap_or(""));
        assert!(
            field.is_some_and(|f| bug.fields().contains(&f)),
            "{bug:?}: {e}"
        );
    }
}

#[test]
fn the_older_generators_are_measured_against_the_same_bugs() {
    // EMPIRICAL control, recorded not asserted: the plain fixed-point sweep (float edges in the
    // registers, hidden state on half of the cases) with each bug planted, same case count. The
    // review found `NegativeSaturation` with none of them.
    let mut rng = rng_for(112);
    for bug in Bug::ALL {
        let mut found = 0;
        for _ in 0..cases(CASES) {
            let seed = rng.next_u64();
            let n = 5 + rng.below(20) as usize;
            let mut s = Scenario::new("old", seed, straight(&mut rng, &[Fam::Fixed], n), n as u64);
            s.prep = Prep {
                simd: rng.below(2) == 1,
                stale: true,
                hidden: rng.below(2) == 1,
                mr_edges: rng.below(2) == 0,
                ..Prep::default()
            };
            s.hook = Some(hook(bug));
            found += u64::from(run(&s).unwrap().run.diff.is_some());
        }
        eprintln!(
            "old generators, {bug:?}: found in {found} of {} cases",
            cases(CASES)
        );
    }
}
