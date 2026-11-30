//! Loop cycle costs, nested loops and loop conditions against the simulators
//! (`docs/research/sharc-seq/gen_loopcost_probe.py`, findings in `docs/research/sharc-loops.md`).
//!
//! VERIFIED: `loopcost_<variant>_measured.txt` is the output of the probe on the CCES 2.12.1
//! ADSP-21489 simulator and `loopcost21_<variant>_measured.txt` the same program on the ADSP-21571
//! cycle-accurate (SHARC+) simulator. Each case writes three words, run twice (cold, then warm):
//! the `EMUCLK` difference around one loop (including the second `EMUCLK` read and two padding
//! NOPs), `I0` (executions of the innermost body) and `I2` (executions of extra outer-body
//! instructions). The model counts one cycle per instruction (`timer.rs`), so the tables below are
//! `simulator - model` cycles: what a cycle cost model for loops (bean ns4-f8ya) must add. Changing
//! the model's timing must update them.
use super::probe_fixture::{measured, Fixture};
use super::Core;

/// One probe case: the model's three words and the simulator's cold and warm words.
struct Case {
    name: String,
    model: [u32; 3],
    cold: [u32; 3],
    warm: [u32; 3],
}

fn names(json: &str) -> Vec<String> {
    let q: Vec<&str> = json.split('"').skip(1).step_by(2).collect();
    let at = q.iter().position(|n| *n == "names").unwrap_or(0);
    q[at + 1..].iter().map(|s| (*s).to_string()).collect()
}

/// Runs the model on the fixture; `false` when it did not reach the exit (the output array is then
/// whatever it had written).
fn run_model(fx: &str, plus: bool) -> (bool, Vec<u32>) {
    let f = Fixture::parse(fx);
    let mut c = Core::new(&[]);
    c.sharc_plus = plus;
    match f.run(&mut c, 400_000) {
        Ok(v) => (true, v),
        Err(_) => (
            false,
            (0..f.words as u32)
                .map(|i| c.dm_read(f.out + i).unwrap_or(0))
                .collect(),
        ),
    }
}

macro_rules! load {
    ($pre:literal, $v:literal) => {
        cases(
            include_str!(concat!(
                "../../../../docs/research/sharc-seq/loopcost",
                $pre,
                "_",
                $v,
                "_fixture.txt"
            )),
            include_str!(concat!(
                "../../../../docs/research/sharc-seq/loopcost",
                $pre,
                "_",
                $v,
                "_measured.txt"
            )),
            include_str!(concat!(
                "../../../../docs/research/sharc-seq/loopcost_",
                $v,
                "_names.json"
            )),
            $pre == "21",
        )
    };
}

fn cases(fx: &str, me: &str, na: &str, plus: bool) -> (bool, Vec<Case>) {
    let (done, got) = run_model(fx, plus);
    let want = measured(me);
    let names = names(na);
    let n = names.len() / 2;
    let w = |o: usize, i: usize| [want[o + 3 * i], want[o + 3 * i + 1], want[o + 3 * i + 2]];
    let cs = (0..n)
        .map(|i| Case {
            name: names[i].clone(),
            model: [got[3 * i], got[3 * i + 1], got[3 * i + 2]],
            cold: w(0, i),
            warm: w(3 * n, i),
        })
        .collect();
    (done, cs)
}

/// Simulator minus model cycles of the cases whose name starts with `prefix`.
fn extra(cs: &[Case], prefix: &str) -> Vec<i64> {
    cs.iter()
        .filter(|c| c.name.starts_with(prefix))
        .map(|c| i64::from(c.cold[0]) - i64::from(c.model[0]))
        .collect()
}

/// Passes `(model I0, simulator I0, model I2, simulator I2)` per case: the words minus the scratch
/// base (the smallest `I2`, from a case that never touches it).
fn passes(c: &[Case]) -> Vec<(i64, i64, i64, i64)> {
    let base = c.iter().map(|x| x.cold[2]).min().unwrap_or(0);
    let p = |w: u32| i64::from(w) - i64::from(base);
    c.iter()
        .map(|x| (p(x.model[1]), p(x.cold[1]), p(x.model[2]), p(x.cold[2])))
        .collect()
}

fn same_counts(cs: &[Case], prefix: &str) -> bool {
    let all = passes(cs);
    cs.iter()
        .zip(all)
        .filter(|(c, _)| c.name.starts_with(prefix))
        .all(|(_, p)| p.0 == p.1 && p.2 == p.3)
}

fn as_i64<const N: usize>(v: [u8; N]) -> Vec<i64> {
    v.iter().map(|x| i64::from(*x)).collect()
}

fn as_i64s<const N: usize>(v: [i8; N]) -> Vec<i64> {
    v.iter().map(|x| i64::from(*x)).collect()
}

const LCNTR_21489: [u8; 30] = [
    4, 3, 3, 1, 1, 1, 4, 1, 0, 1, 1, 1, 4, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1,
];

const AVAC_21489: [u8; 72] = [
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 2, 2, 2, 2, 2, 2, 2, 3,
    2, 2, 2, 2, 2, 2, 2, 2,
];

const NEST2_21489: [u8; 90] = [
    8, 9, 8, 9, 8, 7, 6, 6, 7, 6, 6, 6, 6, 6, 6, 8, 9, 8, 9, 8, 3, 2, 2, 3, 2, 0, 0, 0, 0, 0, 2, 3,
    2, 3, 2, 3, 2, 2, 3, 2, 0, 0, 0, 0, 0, 12, 13, 12, 13, 12, 10, 9, 9, 10, 9, 9, 9, 9, 9, 9, 12,
    13, 12, 13, 12, 4, 3, 3, 4, 3, 0, 0, 0, 0, 0, 3, 4, 3, 4, 3, 4, 3, 3, 4, 3, 0, 0, 0, 0, 0,
];

const NEST3_21489: [u8; 20] = [
    16, 18, 16, 18, 16, 14, 12, 14, 12, 12, 16, 18, 16, 18, 16, 6, 4, 6, 4, 4,
];

const LCNTR_21571: [u8; 30] = [
    11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 0, 11, 11, 11, 0, 0, 0, 11, 11, 0, 0, 0, 0, 11, 0,
    0, 0, 0, 0,
];

const AVAC_21571: [u8; 72] = [
    10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 11, 10, 10, 10, 10, 10,
    10, 10, 10, 11, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10,
    10, 10, 10, 10, 10, 10, 11, 10, 10, 10, 10, 10, 10, 10, 10, 11, 10, 10, 10, 10, 10, 10, 10, 10,
];

const NEST2_21571: [u8; 90] = [
    33, 33, 33, 33, 22, 33, 33, 22, 33, 22, 33, 22, 22, 22, 22, 33, 33, 33, 33, 22, 33, 33, 22, 33,
    22, 33, 22, 22, 22, 22, 33, 33, 33, 33, 22, 33, 33, 22, 33, 22, 11, 0, 0, 0, 0, 44, 33, 33, 33,
    33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 44, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33,
    33, 33, 44, 33, 33, 33, 33, 33, 33, 33, 33, 33, 0, 0, 0, 0, 0,
];

const NEST3_21571: [u8; 20] = [
    77, 66, 66, 66, 66, 66, 66, 66, 66, 44, 77, 66, 66, 66, 66, 66, 66, 66, 66, 44,
];

const NUL_21571: [u8; 48] = [
    31, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 31, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20,
    30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
];

const FLAG_SF_PASS_DELTA_21489: [i8; 69] = [
    2, 2, 2, 2, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, -1, -2, -2, -1, 0, -1, 0, 0, -2, 0, 0, 0, 0, 0, 2, 2,
    2, 2, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, -1, -2, -2, -1, 0, -1, 0, 0, -2, 0, 0, 0, 0, 0, 2, 0, 2, 0,
    4, 3, 4, 4, 4, 3, 4, 3, 4,
];

const FLAG_SF_PASS_DELTA_21571: [i8; 69] = [
    -1, 0, 0, -1, -3, 0, 0, -5, -4, -4, -5, -5, -4, 0, -1, -1, 0, 0, 0, 0, 0, 1, 0, 2, -1, 0, 0, 0,
    -1, 0, 0, -1, -3, 0, 0, -5, -4, -4, -5, -5, -4, 0, -1, -1, 0, 0, 0, 0, 0, 1, 0, 2, -1, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

const ARITH: [&str; 4] = ["until av ", "until not av ", "until ac ", "until not ac "];
const PINS: [&str; 3] = ["until flag", "until not flag", "until sf"];

#[test]
fn a_loop_costs_the_same_on_its_first_and_second_run() {
    // no first-run penalty for any loop shape on either simulator (cold == warm in every word)
    let all = [
        load!("", "loops"),
        load!("", "nest"),
        load!("", "cond"),
        load!("", "lcenot"),
        load!("21", "loops"),
        load!("21", "cond"),
        load!("21", "sfnot"),
        load!("21", "n2"),
        load!("21", "n3"),
        load!("21", "nul"),
    ];
    for (_, cs) in &all {
        assert!(!cs.is_empty());
        for c in cs {
            assert_eq!(c.cold, c.warm, "{}", c.name);
        }
    }
}

#[test]
fn counter_loops_cost_extra_cycles_the_model_lacks() {
    // 21489: N = 1, 2, 3, 4, 8 passes x body of 1..6 instructions, rows in that order
    let (_, a) = load!("", "loops");
    assert_eq!(extra(&a, "lcntr"), as_i64(LCNTR_21489));
    // 21571: +11 for every loop that runs fewer than 12 instructions in total (N x B < 12), else 0
    let (_, b) = load!("21", "loops");
    let e = extra(&b, "lcntr");
    assert_eq!(e, as_i64(LCNTR_21571));
    for (i, e) in e.iter().enumerate() {
        let (n, bl) = ([1, 2, 3, 4, 8][i / 6], i as i64 % 6 + 1);
        assert_eq!(*e, if n * bl < 12 { 11 } else { 0 }, "case {i}");
    }
}

#[test]
fn do_until_loops_cost_a_constant_two_or_ten_extra_cycles() {
    // every DO UNTIL eq/lt case of the loops probe: body 1..6, every flag position, K 1..6
    let (done, a) = load!("", "loops");
    assert!(done);
    assert!(extra(&a, "until").iter().all(|e| *e == 2));
    let (_, b) = load!("21", "loops");
    assert!(extra(&b, "until").iter().all(|e| *e == 10));
    assert_eq!(extra(&b, "until").len(), 55);
}

#[test]
fn loops_pass_counts_match_the_model_in_every_loops_case() {
    for (_, cs) in [load!("", "loops"), load!("21", "loops")] {
        assert!(same_counts(&cs, ""));
    }
}

#[test]
fn nested_counter_loops_run_the_model_pass_counts_and_cost_per_entry() {
    // 90 two-level (No 2/3, Ni 1/2/4, Bi 1..3, five outer shapes) and 20 three-level cases
    let (_, a) = load!("", "nest");
    assert!(same_counts(&a, "nest2 No") && same_counts(&a, "nest3"));
    assert_eq!(extra(&a, "nest2 No"), as_i64(NEST2_21489));
    assert_eq!(extra(&a, "nest3"), as_i64(NEST3_21489));
    let (_, b) = load!("21", "n2");
    let (_, c) = load!("21", "n3");
    assert!(same_counts(&b, "") && same_counts(&c, ""));
    assert_eq!(extra(&b, ""), as_i64(NEST2_21571));
    assert_eq!(extra(&c, ""), as_i64(NEST3_21571));
    // SHARC+: the penalty of 11 is paid on every entry of a short loop, so every total is a multiple of 11
    assert!(extra(&b, "")
        .iter()
        .chain(&extra(&c, ""))
        .all(|e| e % 11 == 0));
}

#[test]
fn nested_arithmetic_loops_differ_from_the_21489_simulator_exactly_where_pinned() {
    let (done, a) = load!("", "nest");
    // an arithmetic outer loop around a counter loop never ends in the model when the outer check
    // instruction is the inner DO (`arith_loop_step` only looks at the innermost loop)
    assert!(!done, "model hangs in `until-lt-outer`");
    let all = passes(&a);
    let diff: Vec<(&str, i64, i64, i64, i64)> = a
        .iter()
        .zip(&all)
        .filter(|(c, p)| c.name.starts_with("nest2 lcntr-outer") && (p.0 != p.1 || p.2 != p.3))
        .map(|(c, p)| (c.name.as_str(), p.0, p.1, p.2, p.3))
        .collect();
    // counter outer, one-instruction arithmetic inner loop: the simulator runs one outer pass fewer
    // (the instruction after a one-instruction loop is skipped, here the outer loop's last one)
    let want = [
        (
            "nest2 lcntr-outer until-lt-inner No2 K3 Bi1 post1",
            14,
            7,
            2,
            1,
        ),
        (
            "nest2 lcntr-outer until-lt-inner No2 K5 Bi1 post1",
            18,
            9,
            2,
            1,
        ),
        (
            "nest2 lcntr-outer until-lt-inner No3 K3 Bi1 post1",
            21,
            14,
            3,
            2,
        ),
        (
            "nest2 lcntr-outer until-lt-inner No3 K5 Bi1 post1",
            27,
            18,
            3,
            2,
        ),
    ];
    assert_eq!(diff, want);
    // the SHARC+ simulator agrees with the model on all 48 of these cases
    let (_, b) = load!("21", "nul");
    assert!(same_counts(&b, ""));
    assert_eq!(extra(&b, ""), as_i64(NUL_21571));
}

#[test]
fn av_and_ac_loop_conditions_match_the_model_and_cost_the_constant() {
    for (cs, want) in [
        (load!("", "cond").1, AVAC_21489),
        (load!("21", "cond").1, AVAC_21571),
    ] {
        for p in ARITH {
            assert!(same_counts(&cs, p), "{p}");
        }
        let e: Vec<i64> = cs
            .iter()
            .filter(|c| ARITH.iter().any(|p| c.name.starts_with(p)))
            .map(|c| i64::from(c.cold[0]) - i64::from(c.model[0]))
            .collect();
        assert_eq!(e, as_i64(want));
    }
}

#[test]
fn flag_and_sf_loop_conditions_differ_from_the_simulators_exactly_where_pinned() {
    // model passes minus simulator passes for FLAG0..3_IN, NOT FLAGn_IN and SF, in probe order: the
    // 21489 reads an undriven FLAGn input as 1 and its SF condition is always true (OQ37); the 21571
    // reads the pin differently again, but its SF follows the bit FIFO like the model
    let delta = |cs: &[Case]| -> Vec<i64> {
        let all = passes(cs);
        cs.iter()
            .zip(all)
            .filter(|(c, _)| PINS.iter().any(|p| c.name.starts_with(p)))
            .map(|(_, p)| p.0 - p.1)
            .collect()
    };
    assert_eq!(
        delta(&load!("", "cond").1),
        as_i64s(FLAG_SF_PASS_DELTA_21489)
    );
    assert_eq!(
        delta(&load!("21", "cond").1),
        as_i64s(FLAG_SF_PASS_DELTA_21571)
    );
    let (_, s) = load!("21", "sfnot");
    assert!(same_counts(&s, "until not sf"));
}

#[test]
fn lce_and_not_lce_as_arithmetic_conditions_differ_on_the_21489() {
    // `lcntr = N` then `DO UNTIL [NOT] LCE` (the 21571 assembler rejects it): the simulator ends both
    // forms alike, the model does not (6 of 12 cases differ)
    let (done, cs) = load!("", "lcenot");
    assert!(done);
    let d = cs
        .iter()
        .zip(passes(&cs))
        .filter(|(_, p)| p.0 != p.1)
        .count();
    assert_eq!(d, 6);
}
