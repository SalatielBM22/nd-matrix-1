//! The arithmetic-loop probes of `docs/research/sharc-seq/` against the simulator.
//!
//! VERIFIED: `loops_measured.txt` is the output of `loops.asm` (generator `gen_loops_probe.py`)
//! on the CCES 2.12.1 ADSP-21489 simulator: for every combination of loop kind, condition, body
//! length 1..6, position of the flag-setting instruction and start value, the final value of a
//! counter decremented once per pass (the number of passes), stored by two instructions right
//! after the loop (an unexecuted one leaves its zero-initialised word). `entry_measured.txt` does
//! the same for conditions that already hold at loop entry with six stores after the loop. The
//! tests run the same machine code on a `Core`.
use super::probe_fixture::{measured, Fixture};
use super::Core;

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/loops_fixture.txt");
const MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/loops_measured.txt");
const ENTRY_FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/entry_fixture.txt");
const ENTRY_MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/entry_measured.txt");

/// Runs `fixture` and returns the index and a description of every case whose `stores` output
/// words differ from the measured ones (the done flag counts as case `usize::MAX`).
fn differing(fixture: &str, measured_text: &str, stores: usize) -> Vec<(usize, String)> {
    let f = Fixture::parse(fixture);
    let want = measured(measured_text);
    let mut c = Core::new(&[]);
    let got = match f.run(&mut c, 5_000_000) {
        Ok(g) => g,
        Err(e) => panic!("model did not finish the probe: {e}"),
    };
    assert_eq!(got.len(), want.len());
    let mut bad: Vec<(usize, String)> = (0..got.len() / stores)
        .filter(|&i| got[stores * i..stores * (i + 1)] != want[stores * i..stores * (i + 1)])
        .map(|i| {
            let (g, w) = (
                &got[stores * i..stores * (i + 1)],
                &want[stores * i..stores * (i + 1)],
            );
            (i, format!("case {i}: got {g:x?} want {w:x?}"))
        })
        .collect();
    if got.last() != want.last() {
        bad.push((usize::MAX, "done flag differs".into()));
    }
    bad
}

fn check(fixture: &str, measured_text: &str, stores: usize) -> Vec<String> {
    differing(fixture, measured_text, stores)
        .into_iter()
        .map(|(_, m)| m)
        .collect()
}

fn assert_no_difference(bad: &[String]) {
    let shown = bad[..bad.len().min(40)].join("\n");
    assert!(
        bad.is_empty(),
        "{} cases differ (first shown):\n{shown}",
        bad.len()
    );
}

#[test]
fn model_runs_the_loop_probe_like_the_simulator() {
    assert_no_difference(&check(FIXTURE, MEASURED, 2));
}

#[test]
fn model_runs_the_entry_probe_like_the_simulator() {
    assert_no_difference(&check(ENTRY_FIXTURE, ENTRY_MEASURED, 6));
}

/// `nested.asm` on the simulator: an outer `LCNTR = 2` loop around an inner `LCNTR = 3` loop (A: the inner
/// loop ends on a plain compute, B: on a compute with a memory access, C: inner count 1 in an outer
/// loop of 3). Found while diffing the PNO bank routine (`docs/research/sharc-routine-diff.md`).
#[test]
fn model_runs_nested_counter_loops_like_the_simulator() {
    assert_no_difference(&check(
        include_str!("../../../../docs/research/sharc-seq/nested_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/nested_measured.txt"),
        9,
    ));
}

const BRANCH_CASES: &str = include_str!("../../../../docs/research/sharc-seq/branch_cases.txt");

/// `(n, q)` of case `i` of `branch_cases.txt` (`kind cond n p k q d`): body length and the index of
/// the jump to the next instruction.
fn branch_case(i: usize) -> (usize, usize) {
    let f: Vec<&str> = BRANCH_CASES
        .lines()
        .nth(i)
        .expect("case")
        .split(' ')
        .collect();
    (f[2].parse().unwrap(), f[5].parse().unwrap())
}

fn branch_differences() -> Vec<(usize, String)> {
    differing(
        include_str!("../../../../docs/research/sharc-seq/branch_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/branch_measured.txt"),
        2,
    )
}

/// Cases where the jump is neither first nor one of the last two body instructions.
fn plain_branch_case(i: usize) -> bool {
    let (n, q) = branch_case(i);
    q != 0 && n - q >= 3
}

/// `branch` probe: a `JUMP` to the next instruction inside the loop body (index `q`, 2 to 6
/// instruction bodies, `eq/ne/lt/le`), two stores after the loop. The assembler warns (ea2019,
/// "branches except immediate calls should not appear in a two instruction ...") when the jump is
/// one of the last two body instructions; those cases and `q = 0` are the known differences below.
/// Every case with `1 <= q <= n - 3` matches the simulator.
#[test]
fn model_runs_jumps_inside_the_loop_body_like_the_simulator() {
    let bad: Vec<String> = branch_differences()
        .into_iter()
        .filter(|&(i, _)| i == usize::MAX || plain_branch_case(i))
        .map(|(_, m)| m)
        .collect();
    assert_no_difference(&bad);
}

/// KNOWN DIFFERENCE (open): in 126 of 440 cases the model differs, all with the jump as the first
/// body instruction (`q = 0`) or in the last two (assembler-restricted): the simulator then does not
/// execute the instruction after the loop, and for `q = 0` with a condition true at entry it does
/// not execute the body instruction the jump lands on. Pinned by count so a model change shows up.
#[test]
fn model_differs_from_the_simulator_for_a_jump_first_or_last_in_the_loop_body() {
    let bad = branch_differences();
    assert!(bad
        .iter()
        .all(|&(i, _)| i == usize::MAX || !plain_branch_case(i)));
    assert_eq!(bad.len(), 126);
}

/// `simd` probe: loops run with `PEYEN` set and PEy's counter `S0` offset from PEx's by -3, 0 or 3
/// (`eq` only 0); four words per case: `R0`, `S0` read after leaving SIMD mode, then `R0` twice.
/// 300 cases, bodies of 1 to 5 instructions: the loop ends when both elements satisfy the condition.
#[test]
fn model_runs_simd_loops_like_the_simulator() {
    assert_no_difference(&check(
        include_str!("../../../../docs/research/sharc-seq/simd_loops_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/simd_loops_measured.txt"),
        4,
    ));
}
