//! Interrupts and cuts at random step boundaries: a run is split into short slices, with a latched
//! interrupt, an `IRPTL` or `IMASK` write, a restarted timer or a scheduled interrupt between
//! them, and compared with the interpreter after every slice.
//!
//! OWNER: W3-FUZZ. `events.rs` draws the cycle of an interrupt before the run; here the host acts
//! at boundaries the engine did not choose (`inject.rs`), the timer raises `TMZHI` from inside the
//! run (the deadline `irq.due` comes from `timer_next_event`, and the engine must stop its block at
//! it), and the exit sweep of `splits.rs` runs over every program shape instead of straight code.
//! Each test that can fail has a planted wrong handler or a deliberately broken variant that it
//! must see.
use super::driver::sweep;
use super::events::{isr, VECTORS};
use super::inject::{random_plan, steps_of, Inject};
use super::knobs::{cases, rng_for};
use super::scenario::{run, Irq, Scenario, Step};
use super::shapes::{control, loops, straight, vary_cfg, ALL, REGS};
use super::sieve::Fam;
use super::splits::split_sweep;
use super::state::Prep;
use crate::core::uop::verify::gen::{Rng, CODE_PC};
use crate::core::uop::verify::mutate::Mutant;

/// Cases per test at the CI bound. ASSUMED: 30 keep the file near 3 s in the debug profile.
const CASES: u64 = 30;

/// A program shape: straight code of some families, a branching program or a loop nest, with the
/// instruction starts its indirect jumps are aimed at.
fn shape(rng: &mut Rng, kind: u32) -> (Vec<u16>, Vec<u32>, &'static [Fam]) {
    match kind % 4 {
        0 => {
            let n = 6 + rng.below(20) as usize;
            (straight(rng, &REGS, n), Vec::new(), &REGS[..])
        }
        1 => {
            let n = 6 + rng.below(20) as usize;
            (straight(rng, &ALL, n), Vec::new(), &ALL[..])
        }
        2 => {
            let n = 6 + rng.below(12) as usize;
            let (p, starts) = control(rng, &REGS, n);
            (p, starts, &REGS[..])
        }
        _ => (loops(rng, &REGS), vec![CODE_PC], &REGS[..]),
    }
}

/// A case of `kind` with interrupts armed (one scheduled so far ahead that it never fires: the
/// vector table, the service routine and the masks are in place) and `plan` as its slices.
fn armed(
    rng: &mut Rng,
    seed: u64,
    kind: u32,
    plan: impl FnOnce(&mut Rng, u64) -> Vec<Step>,
) -> Scenario {
    let (p, starts, fams) = shape(rng, kind);
    let total = 36 + u64::from(rng.below(60));
    let mut s = Scenario::new("interleave", seed, p, total);
    s.prep = Prep {
        simd: rng.below(2) == 1,
        stale: true,
        hidden: rng.below(2) == 1,
        dag: fams.contains(&Fam::Move),
        stack: rng.below(3) as usize,
        ..Prep::default()
    };
    s.cfg = vary_cfg(rng);
    s.targets = starts;
    s.heavy = true;
    s.irq = Some(Irq {
        at: vec![(1 << 40, 11)],
        isr: isr(rng, &REGS),
    });
    s.plan = plan(rng, total);
    s
}

/// Draws cases of the four shapes in turn.
fn draw(mut plan: impl FnMut(&mut Rng, u64) -> Vec<Step>) -> impl FnMut(&mut Rng, u64) -> Scenario {
    let mut n = 0;
    move |rng, seed| {
        n += 1;
        armed(rng, seed, n, &mut plan)
    }
}

#[test]
fn events_injected_at_random_step_boundaries_equal_the_interpreter() {
    let t = sweep(
        "inject",
        80,
        CASES * 2,
        draw(|rng, total| random_plan(rng, total, 6, 96, &VECTORS)),
    );
    assert!(
        t.taken >= t.cases,
        "too few interrupts taken over {} cases: {t:?}",
        t.cases
    );
}

#[test]
fn one_step_at_a_time_with_events_between_equals_the_interpreter() {
    // the narrowest cut: every slice is one step, so every block exits at every uop boundary
    let t = sweep(
        "inject-one",
        81,
        CASES,
        draw(|rng, total| random_plan(rng, total.min(48), 1, 64, &VECTORS)),
    );
    assert!(t.taken > 0, "{t:?}");
}

#[test]
fn a_timer_started_inside_the_run_interrupts_it_at_the_cycle_it_expires() {
    // one long slice after the timer is armed: the engine's block must stop at the deadline the
    // timer put into `irq.due` (`timer_next_event`), not at the end of the slice
    let t = sweep(
        "inject-timer",
        82,
        CASES,
        draw(|rng, total| {
            let timer = Inject::Timer {
                period: 4 + rng.below(20),
                count: 3 + rng.below(12),
            };
            vec![Step::Inject(timer), Step::Run(total)]
        }),
    );
    assert!(
        t.taken >= t.cases,
        "the timer interrupted too few cases: {t:?}"
    );
}

#[test]
fn every_split_of_every_shape_equals_the_uninterrupted_run() {
    // the exit sweep of `splits.rs` on branches, loops and delayed branches, with interrupts armed
    // and a timer running: a split in the middle of a block, of a loop body, of a service routine
    let mut rng = rng_for(83);
    let (mut swept, mut fast) = (0, 0);
    for n in 0..cases(CASES / 2) {
        let seed = rng.next_u64();
        let steps = 14 + rng.below(14);
        let mut s = armed(&mut rng, seed, n as u32, |_, total| vec![Step::Run(total)]);
        s.plan = vec![Step::Run(u64::from(steps))];
        s.irq.as_mut().expect("armed").at = vec![(6 + rng.below(8) as u64, 11)];
        let r = split_sweep(&s, u64::from(steps))
            .unwrap()
            .unwrap_or_else(|d| {
                panic!(
                    "split {} of case {n}: {}\n{}",
                    d.split,
                    d.diff,
                    s.describe()
                )
            });
        swept += r.splits;
        fast += u64::from(r.fast_steps > 0);
    }
    assert!(
        swept > 0 && fast * 5 >= cases(CASES / 2) * 4,
        "{fast} of {} cases ran fast",
        cases(CASES / 2)
    );
}

/// A plan with events and a planted wrong handler: the scenarios the other tests of this file run,
/// plus `m`.
fn mutated(rng: &mut Rng, seed: u64, kind: u32, m: Mutant) -> Scenario {
    let mut s = armed(rng, seed, kind, |rng, total| {
        random_plan(rng, total, 6, 64, &VECTORS)
    });
    s.mutant = Some(m);
    s.nth = rng.below(8) as usize;
    s
}

#[test]
fn a_wrong_handler_is_found_through_the_plans_with_events_and_through_the_split_sweep() {
    let mut rng = rng_for(84);
    for m in [
        Mutant::ResultBit,
        Mutant::Flag,
        Mutant::Stky,
        Mutant::SramWord,
    ] {
        let (mut by_plan, mut by_split) = (false, false);
        for n in 0..cases(60) {
            let seed = rng.next_u64();
            let s = mutated(&mut rng, seed, n as u32, m);
            by_plan |= run(&s).unwrap().run.diff.is_some();
            let steps = steps_of(&s.plan).min(20);
            let mut one = s.clone();
            one.plan = vec![Step::Run(steps)];
            by_split |= split_sweep(&one, steps).unwrap().is_err();
            if by_plan && by_split {
                break;
            }
        }
        assert!(by_plan, "{m:?} was never found through a plan with events");
        assert!(
            by_split,
            "{m:?} was never found by the split sweep over the shapes"
        );
    }
}

#[test]
fn an_event_applied_to_one_core_only_is_seen_at_the_next_slice() {
    // the negative control of the plans above: an event that only the engine core (or only the
    // interpreter core) got must make the comparator report a difference, unless the event changes
    // nothing at all (an `IMASK` that masks what was masked), which the interpreter alone shows
    use crate::core::uop::verify::compare::exact_diff;
    let mut rng = rng_for(85);
    let (mut seen, mut inert) = (0, 0);
    for n in 0..cases(20) {
        let seed = rng.next_u64();
        let s = armed(&mut rng, seed, n as u32, |_, total| vec![Step::Run(total)]);
        let e = Inject::random(&mut rng, &VECTORS);
        let (mut a, mut b) = (s.core(), s.core());
        a.run(12);
        b.run(4);
        e.apply(&mut b);
        b.run(8);
        let changes_the_run = exact_diff(&a, &b).is_some();
        for engine_side in [true, false] {
            let (mut want, mut got) = (s.core(), s.core());
            got.enable_uop(s.cfg.clone(), &s.ranges()).unwrap();
            want.run(4);
            got.run_uop(4);
            e.apply(if engine_side { &mut got } else { &mut want });
            want.run(8);
            got.run_uop(8);
            assert_eq!(
                exact_diff(&want, &got).is_some(),
                changes_the_run,
                "case {n}: {e:?} on the {} core",
                if engine_side { "engine" } else { "interpreter" }
            );
        }
        seen += u64::from(changes_the_run);
        inert += u64::from(!changes_the_run);
    }
    assert!(
        seen >= cases(20) / 2,
        "{seen} events changed the run, {inert} did not"
    );
}
