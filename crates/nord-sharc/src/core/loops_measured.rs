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
use super::uop::config::UopConfig;
use super::uop::verify::compare::exact_diff;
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

/// `branch` probe: a `JUMP` to the next instruction inside the loop body (index `q <= n - 2`, 2 to
/// 6 instruction bodies, `eq/ne/lt/le`), two stores after the loop. All 440 cases match, those with
/// the jump first or second to last in the body included (`arith_jump.rs`).
#[test]
fn model_runs_jumps_inside_the_loop_body_like_the_simulator() {
    assert_no_difference(&check(
        include_str!("../../../../docs/research/sharc-seq/branch_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/branch_measured.txt"),
        2,
    ));
}

/// A core ready to run the `branch` probe, as [`Fixture::run`] sets it up.
fn branch_core(f: &Fixture) -> Core {
    let mut c = Core::new(&[]);
    f.load(&mut c).expect("fixture loads");
    for i in 0..f.words as u32 {
        c.dm_write(f.out + i, f.fill).expect("output is writable");
    }
    c.pc = f.entry;
    c.r[4] = f.out;
    c
}

/// The other execution engines run the `branch` probe to the same state as the interpreter: the
/// uop engine (Tier 1, and Tier 2 with `uop-native`) and the block JIT (`jit`). All of them hand
/// arithmetic loops to the interpreter's `finish_step`.
#[test]
fn the_other_engines_run_the_branch_probe_like_the_interpreter() {
    let f = Fixture::parse(include_str!(
        "../../../../docs/research/sharc-seq/branch_fixture.txt"
    ));
    let mut want = branch_core(&f);
    while want.pc != f.exit {
        want.step().expect("the interpreter runs the probe");
    }
    let steps = want.steps;
    let ranges = [(f.entry, f.exit)];

    let mut tier1 = branch_core(&f);
    tier1
        .enable_uop(UopConfig::default(), &ranges)
        .expect("uop engine arms");
    assert_eq!(tier1.run_uop(steps), None);
    assert_eq!(exact_diff(&want, &tier1), None, "uop tier 1");
    assert!(tier1.uop_stats().steps_uop > 0, "blocks ran");

    #[cfg(feature = "uop-native")]
    {
        let mut native = branch_core(&f);
        let cfg = UopConfig {
            native: true,
            ..UopConfig::default()
        };
        native
            .enable_uop_native(cfg, &ranges)
            .expect("native tier arms");
        assert_eq!(native.run_uop(steps), None);
        assert_eq!(exact_diff(&want, &native), None, "uop native tier");
    }

    #[cfg(feature = "jit")]
    {
        let mut jit = branch_core(&f);
        assert_eq!(jit.run_jit(steps), None);
        assert_eq!((jit.pc, jit.steps), (want.pc, want.steps), "jit");
        for i in 0..f.words as u32 {
            assert_eq!(
                jit.dm_read(f.out + i),
                want.dm_read(f.out + i),
                "jit word {i}"
            );
        }
    }
}

const TRACE_CASES: &str = include_str!("../../../../docs/research/sharc-seq/trace_cases.txt");
const TRACE_MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/trace_measured.txt");

/// The loop of one `trace` case (`gen_loops_probe.py`, `cases_trace`) hand-assembled, because no
/// fixture of the probe's machine code is committed: `do (pc, ..) until cond`, a body in which
/// index `n - 1` is `r0 = r0 - 1`, index `q` a jump to the next instruction and every other index
/// `j` is `i<j> = modify(i<j>, 1)`, then `i6 = modify(i6, 1)` and `i7 = modify(i7, 1)` after the loop
/// in place of the probe's two stores of `r0`. Returns the eight words the probe stored.
fn run_trace_case(cond: u16, n: usize, q: Option<usize>, k: u32) -> Vec<u32> {
    const BASE: u32 = 0x12_0000;
    let modify = |j: u16| [0x1600 | j, 0, 1];
    let at = |index: usize| BASE + 3 + 3 * index as u32;
    let mut program = vec![0x0E00 | cond << 1, 0, 3 * n as u16];
    for j in 0..n {
        if Some(j) == q {
            let target = at(j + 1);
            program.extend([0x063E, (target >> 16) as u16, target as u16]);
        } else if j == n - 1 {
            program.extend([0x013E, 0x0002, 0xA000]);
        } else {
            program.extend(modify(j as u16));
        }
    }
    program.extend(modify(6));
    program.extend(modify(7));
    let mut c = super::support::core_with(&program);
    c.r[0] = k;
    let exit = BASE + program.len() as u32;
    for _ in 0..200 {
        if c.pc == exit {
            break;
        }
        c.step().expect("the trace program runs");
    }
    assert_eq!(c.pc, exit, "the loop ended");
    assert_eq!(
        c.i[7], 1,
        "the second instruction after the loop always runs"
    );
    // the probe's first store of r0 does not execute when the instruction after the loop is skipped
    let first = if c.i[6] == 1 { c.r[0] } else { 0 };
    [first, c.r[0]]
        .into_iter()
        .chain(c.i[..6].to_vec())
        .collect()
}

/// `trace` probe: which body instructions of a loop with a jump run (60 cases, `ne/lt/eq`).
#[test]
fn model_runs_the_same_body_instructions_as_the_trace_probe() {
    let want = measured(TRACE_MEASURED);
    let mut bad = Vec::new();
    for (i, line) in TRACE_CASES.lines().enumerate() {
        let f: Vec<&str> = line.split(' ').collect();
        let cond = match f[1] {
            "eq" => 0,
            "lt" => 1,
            "ne" => 16,
            other => panic!("unexpected condition {other}"),
        };
        let n: usize = f[2].parse().unwrap();
        let q: Option<usize> = f[5].parse().ok();
        let got = run_trace_case(cond, n, q, f[4].parse().unwrap());
        if got != want[8 * i..8 * i + 8] {
            bad.push(format!(
                "{line}: got {got:x?} want {:x?}",
                &want[8 * i..8 * i + 8]
            ));
        }
    }
    assert_eq!(TRACE_CASES.lines().count(), 60);
    assert_no_difference(&bad);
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

/// `exit` probe (bean ns4-llaa): the jump at body index `n - 2` decides the exit, the counter sits
/// before it and the last instruction is counted, so the word tells whether that instruction runs.
#[test]
fn model_runs_the_last_instruction_when_the_jump_decides_the_exit() {
    assert_no_difference(&check(
        include_str!("../../../../docs/research/sharc-seq/exit_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/exit_measured.txt"),
        8,
    ));
}

/// The same probes built for the ADSP-21571 and replayed on a SHARC+ core. The model has no
/// SHARC+ rule for arithmetic loops: the counts below pin where it differs from that simulator
/// (`docs/research/sharc-assumed-forms.md`, OQ37). The images have no such loop on a SHARC+ core.
fn differing_plus(fixture: &str, measured_text: &str, stores: usize) -> Vec<String> {
    let f = Fixture::parse(fixture);
    let want = measured(measured_text);
    let mut c = Core::new(&[]);
    c.sharc_plus = true;
    let got = f.run(&mut c, 5_000_000).expect("the probe runs");
    (0..got.len() / stores)
        .filter(|&i| got[stores * i..stores * (i + 1)] != want[stores * i..stores * (i + 1)])
        .map(|i| {
            let (g, w) = (
                &got[stores * i..stores * (i + 1)],
                &want[stores * i..stores * (i + 1)],
            );
            format!("case {i}: got {g:x?} want {w:x?}")
        })
        .collect()
}

#[test]
fn sharc_plus_loops_probe_differs_where_pinned() {
    let bad = differing_plus(
        include_str!("../../../../docs/research/sharc-seq/loops21_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/loops21_measured.txt"),
        2,
    );
    assert_eq!(bad.len(), 18, "{}", bad.join("\n"));
}

#[test]
fn sharc_plus_entry_probe_differs_where_pinned() {
    let bad = differing_plus(
        include_str!("../../../../docs/research/sharc-seq/entry21_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/entry21_measured.txt"),
        6,
    );
    assert_eq!(bad.len(), 4, "{}", bad.join("\n"));
}

#[test]
fn sharc_plus_branch_probe_differs_where_pinned() {
    let bad = differing_plus(
        include_str!("../../../../docs/research/sharc-seq/branch21_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/branch21_measured.txt"),
        2,
    );
    assert_eq!(bad.len(), 306, "{}", bad.join("\n"));
}

#[test]
fn sharc_plus_trace_probe_differs_where_pinned() {
    let bad = differing_plus(
        include_str!("../../../../docs/research/sharc-seq/trace21_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/trace21_measured.txt"),
        8,
    );
    assert_eq!(bad.len(), 35, "{}", bad.join("\n"));
}

#[test]
fn sharc_plus_exit_probe_differs_where_pinned() {
    let bad = differing_plus(
        include_str!("../../../../docs/research/sharc-seq/exit21_fixture.txt"),
        include_str!("../../../../docs/research/sharc-seq/exit21_measured.txt"),
        8,
    );
    assert_eq!(bad.len(), 78, "{}", bad.join("\n"));
}
