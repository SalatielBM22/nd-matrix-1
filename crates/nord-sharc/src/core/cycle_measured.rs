//! The cycle-cost probe of `docs/research/sharc-seq/` (`gen_cycle_probe.py`) against the simulator.
//!
//! VERIFIED: `cycle_measured.txt` is the output of `cycle.asm` on the CCES 2.12.1 ADSP-21489
//! simulator: the `EMUCLK` difference around 14 short sequences (jumps, calls, loops, memory
//! reads), each run twice. The stored word includes the 1 cycle of the second `EMUCLK` read.
//! The model counts one cycle per instruction (`timer.rs`), so it agrees only where the
//! simulator does too; `KNOWN` pins the cases where it does not (see
//! `docs/research/sharc-cycle-costs.md`).
use super::probe_fixture::{measured, Fixture};
use super::Core;

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/cycle_fixture.txt");
const MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/cycle_measured.txt");
const NAMES: &str = include_str!("../../../../docs/research/sharc-seq/cycle_names.json");

/// `(case, model, simulator)` for every word that differs.
fn differences() -> Vec<(String, u32, u32)> {
    let f = Fixture::parse(FIXTURE);
    let want = measured(MEASURED);
    let mut c = Core::new(&[]);
    let got = f
        .run(&mut c, 2_000_000)
        .unwrap_or_else(|e| panic!("model did not finish the probe: {e}"));
    assert_eq!(got.len(), want.len());
    let names: Vec<&str> = NAMES
        .split('"')
        .skip(1)
        .step_by(2)
        .skip_while(|n| *n != "names")
        .skip(1)
        .collect();
    (0..got.len())
        .filter(|&i| got[i] != want[i])
        .map(|i| {
            (
                names.get(i).copied().unwrap_or("done").to_string(),
                got[i],
                want[i],
            )
        })
        .collect()
}

/// The cases where the model (1 cycle per instruction) and the simulator differ, as
/// `(case, model, simulator)` for the first pass; the second pass of each case is identical.
/// NOT MODELLED: a non-delayed branch costs 4 cycles on the simulator, a delayed one 2, a flag
/// read right after `COMP` adds 1, a one-instruction loop adds 1, a `PM` data read adds 1 and a
/// dual `DM`+`PM` read adds 2. Changing the model must update this list.
const KNOWN: [(&str, u32, u32); 9] = [
    ("jump next", 3, 6),
    ("jump (db) 2 nop", 5, 6),
    ("if eq jump taken", 5, 9),
    ("if ne jump not taken", 6, 7),
    ("call/rts", 5, 14),
    ("call (db)/rts (db)", 9, 14),
    ("lcntr 4 loop of 1", 6, 7),
    ("pm read", 2, 3),
    ("dm+pm dual read", 2, 4),
];

#[test]
fn model_cycle_counts_differ_from_the_simulator_exactly_where_pinned() {
    let got = differences();
    let first: Vec<(&str, u32, u32)> = got
        .iter()
        .filter(|d| !d.0.ends_with(" #2"))
        .map(|d| (d.0.as_str(), d.1, d.2))
        .collect();
    assert_eq!(first, KNOWN, "differences changed");
    let second: Vec<(String, u32, u32)> = got
        .iter()
        .filter(|d| d.0.ends_with(" #2"))
        .map(|d| (d.0.trim_end_matches(" #2").to_string(), d.1, d.2))
        .collect();
    let again: Vec<(String, u32, u32)> = KNOWN
        .iter()
        .map(|(n, a, b)| (n.to_string(), *a, *b))
        .collect();
    assert_eq!(
        second, again,
        "the second pass of each case equals the first"
    );
}

#[test]
fn sequences_without_branches_or_memory_stalls_count_like_the_simulator() {
    let names: Vec<String> = differences().into_iter().map(|d| d.0).collect();
    for ok in [
        "nop x1",
        "nop x4",
        "comp then 3 nops",
        "lcntr 4 loop of 3",
        "dm read x2",
    ] {
        assert!(
            !names.iter().any(|n| n.starts_with(ok)),
            "{ok} should agree"
        );
    }
}
