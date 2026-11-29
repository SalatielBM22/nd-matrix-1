//! OWNER: W3-VERIF. Layer L5, mutation testing of the lowering and the executors: the switch, the
//! report and the central registry of every mutant id ([`BLOCKS`], [`MUTANTS`]).
//!
//! Spec (design note 8, layer L5, WP W3-VERIF): at least 40 mutants (flip a carry rule, drop a
//! rotate, swap write-back order, wrong condition polarity, off-by-one `done`, wrong `last_pc`).
//! A mutant is a `cfg(test)` branch inside a lowerer or an executor, `if mutants::is_active(N)
//! { wrong } else { right }`, enabled for the current thread only through [`with`]. [`run_all`]
//! runs the L0 and L1 suites once per mutant at the default case count and records which ones
//! failed; a mutant that survives is a hole in the oracle. The kill rate must be at least 95 %,
//! and the comparator itself has mutants (a comparator that ignores a field must be caught).
//!
//! Ids are reserved per work package so the sites can be written in parallel without a clash:
//! `0..=99` W1-DP, `100..=199` W1-MEM, `200..=299` W1-FLOW, `300..=399` W1-XALU and W1-XMEM,
//! `400..=499` W2-XCORE, `500..=599` W2-PEEP, `600..=639` and `660..=669` W2-DRV, `640..=649`
//! W3-LOOP, `650..=659` W1-CACHE, `670..=699` the executor fast arms (`exec_flow/fast.rs`;
//! 670..=684 are used), `700..=799` the comparator, `800..=893` the native lowerers and `894..=899` W3-NINT (native backend, store order), `900..=949`
//! W2-MUL (`lower_mul.rs`; the dispatch site in `exec_alu.rs` is 317 of the W1-XALU block). A site
//! uses `is_active(<its id>)` (or its file's `mutant(..)`, `pick(..)` or `m(..)` wrapper); W3-VERIF
//! registers the `(id, name)` pairs in
//! [`MUTANTS`] (an edit of this file owned by W3-VERIF). `registry` (`mutants/registry.rs`) checks
//! that every registered id is unique, inside its block, consulted by a site, listed in its owner's
//! own table and killed by a named suite, and that no site is left unregistered.

#![allow(dead_code)]

mod table;

use std::cell::Cell;

thread_local! {
    static ACTIVE: Cell<Option<u32>> = const { Cell::new(None) };
}

/// An id block reserved for one work package: `(owner, first id, last id)`, both ends included.
/// The blocks do not overlap and every registered id lies in exactly one of them
/// (`registry::every_registered_id_is_unique_and_inside_a_block`).
pub(crate) const BLOCKS: &[(&str, u32, u32)] = &[
    ("W1-DP", 0, 99),
    ("W1-MEM", 100, 199),
    ("W1-FLOW", 200, 299),
    // ASSUMED: the shared block `300..=399` is split `300..=349` W1-XALU (`exec_alu.rs`, with the
    // multiply dispatch 314..=317) and `350..=399` W1-XMEM (`exec_mem.rs`); it is the split the
    // two owners' own tables use, and no id of one crosses into the other.
    ("W1-XALU", 300, 349),
    ("W1-XMEM", 350, 399),
    ("W2-XCORE", 400, 499),
    // `500..=529` flagopt, `530..=559` fuse, `560..=589` pred (the tables of those files).
    ("W2-PEEP", 500, 599),
    // The block `600..=699`: the driver takes `600..=639` and its stale-seam sites `660..=669`,
    // W3-LOOP `640..=649` (`loopshape.rs`, `loopwatch.rs`), W1-CACHE `650..=659`, the executor
    // fast arms `670..=699`.
    ("W2-DRV", 600, 639),
    ("W3-LOOP", 640, 649),
    ("W1-CACHE", 650, 659),
    ("W2-DRV", 660, 669),
    ("W2-XFAST", 670, 699),
    ("comparator", 700, 799),
    ("W2-NDP", 800, 849),
    ("W2-NMEM", 850, 879),
    ("W2-NFLOW", 880, 893),
    // the order of two stores (894, 895) and the native backend (896..=899)
    ("W3-NINT", 894, 899),
    ("W2-MUL", 900, 949),
];

/// The owning block of `id` (its name in [`BLOCKS`]), if the id lies in one.
pub(crate) fn block_of(id: u32) -> Option<&'static str> {
    BLOCKS
        .iter()
        .find(|&&(_, lo, hi)| (lo..=hi).contains(&id))
        .map(|&(owner, _, _)| owner)
}

pub(crate) use table::MUTANTS;

/// The mutant enabled on this thread, if any.
pub(crate) fn active() -> Option<u32> {
    ACTIVE.with(Cell::get)
}

/// Whether mutant `id` is enabled on this thread (the guard of a mutant site).
pub(crate) fn is_active(id: u32) -> bool {
    active() == Some(id)
}

/// Run `f` with mutant `id` enabled on this thread; the previous state is restored even when `f`
/// panics (a failing oracle panics, which is how a mutant is killed).
pub(crate) fn with<R>(id: u32, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<u32>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.with(|a| a.set(self.0));
        }
    }
    let _restore = Restore(ACTIVE.with(|a| a.replace(Some(id))));
    f()
}

/// Outcome of a mutation run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub total: usize,
    pub killed: usize,
    /// Names of the mutants no test failed on.
    pub survivors: Vec<&'static str>,
}

impl Report {
    /// Killed fraction in `0.0..=1.0` (1.0 for an empty report: nothing survived).
    pub fn kill_rate(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.killed as f64 / self.total as f64
        }
    }
}

/// Run `oracle` (the L0 and L1 suites, returning `true` when it passes) once per mutant. The
/// skeleton has no mutants, so the report is empty.
pub(crate) fn run_all(oracle: impl Fn() -> bool + std::panic::RefUnwindSafe) -> Report {
    let mut report = Report::default();
    for &(id, name) in MUTANTS {
        report.total += 1;
        let passed = std::panic::catch_unwind(|| with(id, &oracle)).unwrap_or(false);
        if passed {
            report.survivors.push(name);
        } else {
            report.killed += 1;
        }
    }
    report
}

#[cfg(test)]
mod registry;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mutant_is_active_only_inside_with_and_the_state_is_restored() {
        assert_eq!(active(), None);
        with(3, || {
            assert!(is_active(3) && !is_active(4));
            with(4, || assert!(is_active(4) && !is_active(3)));
            assert!(is_active(3), "the outer mutant is back");
        });
        assert_eq!(active(), None);
    }

    #[test]
    fn the_state_is_restored_when_the_oracle_panics() {
        let caught = std::panic::catch_unwind(|| with(7, || panic!("killed")));
        assert!(caught.is_err());
        assert_eq!(active(), None);
    }

    #[test]
    fn the_switch_is_per_thread() {
        with(1, || {
            assert!(std::thread::spawn(active).join().unwrap().is_none());
            assert!(is_active(1));
        });
    }

    #[test]
    fn kill_rate_counts_survivors_and_an_empty_report_is_clean() {
        assert_eq!(Report::default().kill_rate(), 1.0);
        let r = Report {
            total: 40,
            killed: 38,
            survivors: vec!["a", "b"],
        };
        assert!((r.kill_rate() - 0.95).abs() < 1e-12);
    }

    #[test]
    fn registered_ids_are_unique() {
        let mut ids: Vec<u32> = MUTANTS.iter().map(|m| m.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), MUTANTS.len());
    }

    #[test]
    fn run_all_runs_the_oracle_once_per_registered_mutant() {
        let never_fails = run_all(|| true);
        assert_eq!(
            (
                never_fails.total,
                never_fails.killed,
                never_fails.survivors.len()
            ),
            (MUTANTS.len(), 0, MUTANTS.len()),
            "an oracle that never fails kills nothing"
        );
        let always_fails = run_all(|| false);
        assert_eq!(
            (always_fails.total, always_fails.killed),
            (MUTANTS.len(), MUTANTS.len())
        );
        assert_eq!(always_fails.kill_rate(), 1.0);
    }
}
