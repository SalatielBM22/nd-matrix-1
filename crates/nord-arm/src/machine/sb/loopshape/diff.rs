//! OWNER: W3-LOOP (tests). Differential suites of the loop skip: loop programs of every shape
//! against the interpreter at every budget (the L1-style sweep of the spec, section 7), through
//! the cacheless trace driver and through the cached tier driver, plus schedules with `until`,
//! `stop_pc` and hooks, and the deterministic counters of the spec rows.
//!
//! The suites are plain functions so `kills.rs` can replay them under one mutant at a time.

use super::cases::{cases, measured, Want};
use super::{stats, stats_reset, without_skip};
use crate::machine::sb::run::run_sb_full;
use crate::machine::sb::testgen::CODE;
use crate::machine::sb::testgen::{
    drive_traces, machine_from, random_schedule, schedule_vs_oracle, sweep_vs_oracle,
};
use crate::machine::sb::testkit::Rng;
use crate::machine::sb::{SbConfig, SbState};
use crate::machine::{Machine, Stop};

type Driver = Box<dyn FnMut(&mut Machine, u64, u32, Option<u32>) -> (u64, Stop)>;

fn cached(cfg: SbConfig) -> impl FnMut() -> Driver {
    move || {
        let mut sb = SbState {
            cfg: cfg.clone(),
            ..SbState::default()
        };
        Box::new(move |m, n, u, st| run_sb_full(m, &mut sb, n, u, st))
    }
}

fn cacheless() -> impl FnMut() -> Driver {
    || Box::new(drive_traces)
}

/// Every case against the interpreter: the first slice ends after each of `budgets`, the second
/// runs `rest` more, so the budget expires at every position of the first laps and in the
/// middle of skipped stretches.
fn sweep(mk: &mut dyn FnMut() -> Driver, budgets: std::ops::RangeInclusive<u64>, rest: u64) {
    for c in cases() {
        let m = machine_from(&c.program, true);
        sweep_vs_oracle(&m, budgets.clone(), rest, &mut *mk)
            .unwrap_or_else(|e| panic!("{}: {e}", c.name));
    }
}

/// The cacheless trace driver over the sweep (the executor alone).
pub(super) fn executor_sweep() {
    sweep(&mut cacheless(), 1..=14, 130);
}

/// The cached tier driver (chaining, hot counts, stale drain) over the sweep, with the whole
/// trace and with a trace cap of 3 uops (a loop split over several traces).
pub(super) fn driver_sweep() {
    sweep(&mut cached(SbConfig::on()), 1..=14, 130);
    let capped = SbConfig {
        max_uops: 3,
        ..SbConfig::on()
    };
    sweep(&mut cached(capped), 1..=9, 60);
}

/// Schedules with `until`, `stop_pc` and hooks between slices (seeded, deterministic).
pub(super) fn schedules() {
    for c in cases() {
        let m = machine_from(&c.program, true);
        for seed in 0..6u64 {
            let s = random_schedule(&mut Rng::new(seed * 31 + 7), &c.program, 5);
            let mut mk = cached(SbConfig::on());
            schedule_vs_oracle(&m, &s, &mut *mk())
                .unwrap_or_else(|e| panic!("{} seed {seed}: {e}", c.name));
        }
    }
}

/// Long runs at budgets that expire at each offset of a lap, against the interpreter.
pub(super) fn long_runs() {
    for c in cases().into_iter().filter(|c| c.want == Want::Counted) {
        let m = machine_from(&c.program, true);
        for rest in [1999u64, 2000, 2001] {
            sweep_vs_oracle(&m, 100..=102, rest, cached(SbConfig::on()))
                .unwrap_or_else(|e| panic!("{} rest {rest}: {e}", c.name));
        }
    }
}

#[test]
fn the_executor_equals_the_interpreter_at_every_budget() {
    executor_sweep();
}

#[test]
fn the_cached_driver_equals_the_interpreter_at_every_budget() {
    driver_sweep();
}

#[test]
fn schedules_with_stops_and_hooks_equal_the_interpreter() {
    schedules();
}

#[test]
fn long_runs_expire_at_every_offset_of_a_skipped_stretch() {
    long_runs();
}

#[test]
fn the_skip_runs_for_counted_loops_and_for_nothing_else() {
    for c in cases() {
        let mut m = machine_from(&c.program, true);
        let mut sb = SbState {
            cfg: SbConfig::on(),
            ..SbState::default()
        };
        stats_reset();
        run_sb_full(&mut m, &mut sb, 3000, 0, None);
        let (_, skipped) = stats();
        match c.want {
            Want::Counted => {
                // a counter that starts below 8 or already at its limit has nothing to skip
                let c0 = c.program.regs[0];
                let trivial = c0 < 8 || (c.name.contains("blo") && c0 >= 99);
                assert!(skipped > 0 || trivial, "{}: nothing skipped", c.name);
            }
            _ => assert_eq!(
                skipped, 0,
                "{}: skipped laps of a loop that is not a counter",
                c.name
            ),
        }
    }
}

/// Uops dispatched by the executor from the first lap to the `b .`: `(name, laps, instructions,
/// before, after)` with the closed form off and on. The spec rows of section 5.1.
pub(super) fn dispatch_rows() -> Vec<(&'static str, u64, u64, u64, u64)> {
    measured()
        .into_iter()
        .map(|(name, p, laps)| {
            // an `until` on the page of a trace keeps the trace out (I7): take the loop's length
            // from the interpreter and run exactly that many instructions instead
            let until = CODE + 4 * (p.segments[0].1.len() as u32 - 1);
            let mut oracle = machine_from(&p, false);
            let (budget, why) = oracle.run(100_000, until, None);
            assert_eq!(why, Stop::Until, "{name}");
            let run = |off: bool| {
                let mut m = machine_from(&p, true);
                let mut sb = SbState {
                    cfg: SbConfig::on(),
                    ..SbState::default()
                };
                stats_reset();
                let go = |m: &mut Machine, sb: &mut SbState| run_sb_full(m, sb, budget, 0, None);
                let (n, why) = if off {
                    without_skip(|| go(&mut m, &mut sb))
                } else {
                    go(&mut m, &mut sb)
                };
                assert_eq!(
                    (n, why, m.cpu.r[15]),
                    (budget, Stop::Budget, until),
                    "{name}"
                );
                (n, m.cpu.r[0], stats().0)
            };
            let (n_off, r_off, before) = run(true);
            let (n_on, r_on, after) = run(false);
            assert_eq!(
                (n_off, r_off),
                (n_on, r_on),
                "{name}: the same state either way"
            );
            (name, laps, n_on, before, after)
        })
        .collect()
}

#[test]
fn the_dispatch_counters_of_the_spec_rows_are_these() {
    let rows = dispatch_rows();
    for r in &rows {
        println!("ROW {r:?}");
    }
    // (laps, instructions, uops dispatched before, after): the lap that cannot be proved runs
    // for real (3 uops), the skip, one more real lap, then the budget ends in tier 1
    let want = [
        ("subs rc,rc,#1 ; bne", 1000, 2000, 2999, 5),
        ("subs rc,rc,#3 ; bne", 1000, 2000, 2999, 5),
        ("sub rc,rc,#1 ; cmp rc,#0 ; bne", 1000, 3000, 2999, 5),
        ("add rc,rc,#1 ; cmp rc,#1024 ; bne", 1024, 3072, 3071, 5),
        ("add rc,rc,#4 ; cmp rc,#1024 ; blo", 256, 768, 767, 5),
    ];
    assert_eq!(rows, want);
}
