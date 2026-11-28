//! Exactness before timing (`lle-gates`): a group whose engines disagree, or whose rows are not
//! steady, or whose run broke, has shown nothing about speed. The check compares each candidate
//! engine with its reference: the steps of every measured pass and the end state (a hash of the
//! data memory words and the pc for SHARC; the machine state hash and the message digest for ARM).
//! A mismatch, a row that did not return to its poll loop (or stop on its budget) and a run that
//! failed for a reason other than being unavailable are findings; any finding means the group is
//! `EXACTNESS FAILED`: no gate gets a verdict and the exit code is 3.

use crate::sched::{Measured, Series};
use nord_sharc::core::Core;
use nord_sharc::runner::pass::snapshot;

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

/// FNV-1a over 32-bit words.
pub fn fnv_words(words: impl IntoIterator<Item = u32>, seed: u64) -> u64 {
    words.into_iter().fold(seed, |h, w| {
        w.to_le_bytes()
            .iter()
            .fold(h, |h, b| (h ^ u64::from(*b)).wrapping_mul(FNV_PRIME))
    })
}

/// Hash of a SHARC core's data memory words (the watched windows of `runner::pass::snapshot`) and
/// its pc. Registers are not in it: `uop-checked` compares those (`exact_diff`).
pub fn core_fingerprint(core: &mut Core) -> u64 {
    let pc = core.pc;
    fnv_words(snapshot(core).into_iter().chain([pc]), FNV_OFFSET)
}

/// Hash of two numbers (the ARM state hash and message digest).
pub fn pair_fingerprint(a: u64, b: u64) -> u64 {
    fnv_words(
        [a as u32, (a >> 32) as u32, b as u32, (b >> 32) as u32],
        FNV_OFFSET,
    )
}

/// What the check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exactness {
    /// Reasons the group is `EXACTNESS FAILED`.
    pub failures: Vec<String>,
    /// Things that were not checked (no reference row, an engine that compared nothing).
    pub notes: Vec<String>,
}

impl Exactness {
    pub fn failed(&self) -> bool {
        !self.failures.is_empty()
    }
}

fn total_steps(s: &Series) -> Option<u64> {
    let r = s.runs.last()?;
    (!r.steps.is_empty()).then(|| r.steps.iter().sum())
}

fn fingerprint(s: &Series) -> Option<u64> {
    s.runs.last()?.fingerprint
}

/// Whether every run of the series ended in the same state (the runs are deterministic).
fn runs_agree(s: &Series) -> bool {
    let fp: Vec<_> = s.runs.iter().map(|r| r.fingerprint).collect();
    let st: Vec<u64> = s.runs.iter().map(|r| r.steps.iter().sum()).collect();
    fp.windows(2).all(|w| w[0] == w[1]) && st.windows(2).all(|w| w[0] == w[1])
}

/// The findings of one group. `pairs` are `(reference, candidate)` row labels.
pub fn check(m: &Measured, pairs: &[(&str, &str)]) -> Exactness {
    let mut e = Exactness::default();
    for s in &m.series {
        if s.broken() {
            e.failures
                .push(format!("{}: {}", s.label, s.error().unwrap_or("failed")));
        } else if !s.runs.is_empty() && s.runs.iter().any(|r| !r.steady) {
            e.failures.push(format!(
                "{}: a pass or tick did not end where it should (not a steady state)",
                s.label
            ));
        }
        if !s.runs.is_empty() && !runs_agree(s) {
            e.failures.push(format!(
                "{}: repeated runs ended in different states (not deterministic)",
                s.label
            ));
        }
        let skipped = s
            .runs
            .last()
            .and_then(|r| r.counters.as_ref())
            .map_or(0, |c| c.replay.skipped);
        if skipped > 0 {
            e.notes.push(format!(
                "{}: {skipped} pass(es) could not be replayed on the interpreter (peripheral models): that engine showed no exactness",
                s.label
            ));
        }
    }
    let find = |label: &str| {
        m.series
            .iter()
            .find(|s| s.label == label && !s.runs.is_empty())
    };
    for (r, c) in pairs {
        let Some(cand) = find(c) else { continue };
        let Some(reference) = find(r) else {
            e.notes
                .push(format!("{c}: not compared, there is no {r} row"));
            continue;
        };
        if let (Some(a), Some(b)) = (total_steps(reference), total_steps(cand)) {
            if a != b {
                e.failures
                    .push(format!("{c} ran {b} steps where {r} ran {a}"));
            }
        }
        match (fingerprint(reference), fingerprint(cand)) {
            (Some(a), Some(b)) if a != b => {
                e.failures.push(format!(
                    "{c} ended in a different state than {r} ({b:016x} vs {a:016x})"
                ));
            }
            (None, _) | (_, None) => e
                .notes
                .push(format!("{c}: no end state to compare with {r}")),
            _ => {}
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sched::{RunError, Sample};

    fn series(label: &str, steps: u64, fp: u64) -> Series {
        Series {
            label: label.into(),
            timed: true,
            runs: vec![Sample {
                us: vec![1.0],
                steps: vec![steps, steps],
                steady: true,
                fingerprint: Some(fp),
                ..Sample::default()
            }],
            ..Series::default()
        }
    }

    fn group(rows: Vec<Series>) -> Measured {
        Measured {
            series: rows,
            ..Measured::default()
        }
    }

    const PAIRS: [(&str, &str); 1] = [("interp", "uop")];

    #[test]
    fn engines_that_agree_on_steps_and_state_pass_the_check() {
        let m = group(vec![series("interp", 100, 7), series("uop", 100, 7)]);
        assert_eq!(check(&m, &PAIRS), Exactness::default());
    }

    #[test]
    fn a_different_step_count_or_end_state_is_a_failure_that_names_both_engines() {
        let steps = check(
            &group(vec![series("interp", 100, 7), series("uop", 98, 7)]),
            &PAIRS,
        );
        assert!(
            steps.failed() && steps.failures[0].contains("uop ran 196 steps where interp ran 200")
        );
        let state = check(
            &group(vec![series("interp", 100, 7), series("uop", 100, 8)]),
            &PAIRS,
        );
        assert!(
            state.failures[0].contains("different state than interp"),
            "{state:?}"
        );
    }

    #[test]
    fn a_broken_or_non_steady_row_fails_but_an_unavailable_one_does_not() {
        let mut broken = series("uop-checked", 0, 0);
        broken.runs.clear();
        broken.failure = Some(RunError::Broken("difference at pass 3".into()));
        let mut native = series("uop-native", 0, 0);
        native.runs.clear();
        native.failure = Some(RunError::Unavailable("feature off".into()));
        let mut idle = series("uop", 100, 7);
        idle.runs[0].steady = false;
        let e = check(&group(vec![broken, native, idle]), &PAIRS);
        assert_eq!(e.failures.len(), 2, "{e:?}");
        assert!(e.failures[0].contains("difference at pass 3"));
        assert!(e.failures[1].contains("uop: a pass or tick did not end"));
    }

    #[test]
    fn a_candidate_without_a_reference_is_a_note_not_a_pass_or_a_failure() {
        let e = check(&group(vec![series("uop", 100, 7)]), &PAIRS);
        assert!(!e.failed() && e.notes[0].contains("no interp row"), "{e:?}");
    }

    #[test]
    fn runs_of_one_engine_must_agree_with_each_other() {
        let mut s = series("interp", 100, 7);
        let mut again = s.runs[0].clone();
        again.fingerprint = Some(9);
        s.runs.push(again);
        let e = check(&group(vec![s]), &PAIRS);
        assert!(e.failures[0].contains("not deterministic"), "{e:?}");
    }

    #[test]
    fn the_fingerprints_depend_on_every_word_and_on_the_order() {
        assert_ne!(fnv_words([1, 2], FNV_OFFSET), fnv_words([2, 1], FNV_OFFSET));
        assert_ne!(fnv_words([1, 2], FNV_OFFSET), fnv_words([1, 3], FNV_OFFSET));
        assert_ne!(pair_fingerprint(1, 2), pair_fingerprint(2, 1));
    }
}
