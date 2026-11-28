//! OWNER: W3-LOOP (tests). Layer L5 for the sites of `loopshape.rs` (ids `640..=646`): each
//! mutant is replayed against the suites below in order of cost and must fail one, and the
//! differential sweep of the executor alone must fail every one of them (the unit suites are not
//! what stands between a wrong closed form and the firmware).

use super::{diff, tests, MUTANTS};
use crate::machine::sb::loopwatch::{tests as watch, MUTANTS as WATCH_MUTANTS};
use crate::machine::sb::mutants::{self, with};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// The suites in order of cost.
const SUITES: [(&str, fn()); 6] = [
    ("shapes", tests::shapes),
    ("closed form", tests::closed_form),
    ("idle programs", watch::idle_programs),
    ("generated programs", watch::generated_suite),
    ("executor sweep", diff::executor_sweep),
    ("cached driver sweep", diff::driver_sweep),
];

/// The first suite that fails under mutant `id`.
fn killer(id: u32) -> Option<&'static str> {
    SUITES
        .iter()
        .find(|(_, run)| catch_unwind(AssertUnwindSafe(|| with(id, run))).is_err())
        .map(|(name, _)| *name)
}

#[test]
fn every_mutant_of_the_loop_package_is_killed_by_a_named_suite() {
    let expected = [
        (640, "closed form"),
        (641, "closed form"),
        (642, "closed form"),
        (643, "closed form"),
        (644, "closed form"),
        (645, "shapes"),
        (646, "closed form"),
    ];
    assert_eq!(MUTANTS.len(), expected.len());
    for (id, name) in MUTANTS.iter().chain(WATCH_MUTANTS) {
        if *id >= 647 {
            // the watch is killed by the tick comparison (`loopwatch/tests.rs`)
            let by = killer(*id);
            assert!(
                matches!(by, Some("idle programs" | "generated programs")),
                "mutant {id}: {name}: {by:?}"
            );
            continue;
        }
        let want = expected.iter().find(|e| e.0 == *id).map(|e| e.1);
        assert_eq!(killer(*id), want, "mutant {id}: {name}");
    }
    assert_eq!(mutants::active(), None, "nothing stays switched on");
}

#[test]
fn the_differential_sweep_alone_kills_every_mutant_of_the_loop_skip() {
    for (id, name) in MUTANTS {
        let failed = catch_unwind(AssertUnwindSafe(|| with(*id, diff::executor_sweep))).is_err();
        assert!(failed, "mutant {id} survived the sweep: {name}");
    }
}

#[test]
fn the_unmutated_suites_pass_and_the_ids_are_in_the_block() {
    for (name, run) in &SUITES[..2] {
        catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| panic!("suite {name} fails"));
    }
    let mut ids: Vec<u32> = MUTANTS.iter().map(|m| m.0).collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n);
    assert!(ids.iter().all(|id| (640..=649).contains(id)));
    for (name, run) in &SUITES[..2] {
        let failed = catch_unwind(AssertUnwindSafe(|| with(649, run))).is_err();
        assert!(
            !failed,
            "a site that does not exist is never killed ({name})"
        );
    }
}
