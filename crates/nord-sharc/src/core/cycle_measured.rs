//! The cycle-cost probes of `docs/research/sharc-seq/` (`gen_cycle_probe.py`) against the simulators.
//!
//! VERIFIED: `cycle_measured.txt` is the output of `cycle.asm` on the CCES 2.12.1 ADSP-21489
//! simulator and `cycle21_measured.txt` the same program built for the ADSP-21571 cycle-accurate
//! SHARC+ simulator: the `EMUCLK` difference around 54 short sequences (jumps, calls, loops, memory
//! accesses, one probe per stall category the 21571 pipeline names), run twice. The stored word
//! includes the 1 cycle of the second `EMUCLK` read. Pass 2 runs the same code as pass 1 again
//! (warm instruction fetch and branch target buffer). The model counts one cycle per instruction
//! (`timer.rs`), so it agrees only where the simulator does too; the `KNOWN_*` tables pin every
//! case where it does not, as `(case, model, simulator)` (see
//! `docs/research/sharc-stall-probes.md` and `sharc-cycle-costs.md`). Changing the model's timing
//! must update these tables.
use super::probe_fixture::{measured, Fixture};
use super::Core;

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/cycle_fixture.txt");
const MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/cycle_measured.txt");
const NAMES: &str = include_str!("../../../../docs/research/sharc-seq/cycle_names.json");
const FIXTURE21: &str = include_str!("../../../../docs/research/sharc-seq/cycle21_fixture.txt");
const MEASURED21: &str = include_str!("../../../../docs/research/sharc-seq/cycle21_measured.txt");
const NAMES21: &str = include_str!("../../../../docs/research/sharc-seq/cycle21_names.json");

fn case_names(json: &str) -> Vec<&str> {
    json.split('"')
        .skip(1)
        .step_by(2)
        .skip_while(|n| *n != "names")
        .skip(1)
        .collect()
}

/// `(case, model, simulator)` for every word that differs.
fn diffs(fixture: &str, meas: &str, names: &str, plus: bool) -> Vec<(String, u32, u32)> {
    diffs_with(fixture, meas, names, plus, false)
}

/// As [`diffs`], with the opt-in cycle costs (`cycle_costs.rs`) switched on or off.
fn diffs_with(
    fixture: &str,
    meas: &str,
    names: &str,
    plus: bool,
    costs: bool,
) -> Vec<(String, u32, u32)> {
    let f = Fixture::parse(fixture);
    let want = measured(meas);
    let mut c = Core::new(&[]);
    c.sharc_plus = plus;
    c.cycle_costs = costs;
    let got = f
        .run(&mut c, 2_000_000)
        .unwrap_or_else(|e| panic!("model did not finish the probe: {e}"));
    assert_eq!(got.len(), want.len());
    let names = case_names(names);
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

/// ADSP-21489 simulator, both passes. NOT MODELLED: a non-delayed branch costs 4 cycles, a delayed
/// one 2, a flag read right after `COMP` adds 1, a one-instruction loop adds 1, a `PM` data read
/// adds 1 on the first pass only (instruction fetch conflict, gone once the code is cached), a
/// dual `DM`+`PM` read adds 2 then 1, a write to MODE2 adds 1, a DAG register load right before a
/// use adds 2, `POP PCSTK` and a `RTS` right after `CALL` add 3 and 9, `RTI` adds 9.
const KNOWN_21489: [(&str, u32, u32); 37] = [
    ("jump next", 3, 6),
    ("jump (db) 2 nop", 5, 6),
    ("if eq jump taken", 5, 9),
    ("if ne jump not taken", 6, 7),
    ("call/rts", 5, 14),
    ("call (db)/rts (db)", 9, 14),
    ("lcntr 4 loop of 1", 6, 7),
    ("pm read", 2, 3),
    ("dm+pm dual read", 2, 4),
    ("cat sreg change: mode2 write then nop", 4, 5),
    ("cat dag load: i2 then dm read", 3, 5),
    ("cat dag load: m2 then dm read", 3, 5),
    ("cat dag load: i2 reg move then dm read", 4, 6),
    ("cat conditional branch: if eq jump (db) taken", 7, 9),
    ("cat pc stack pop: rts right after call", 6, 15),
    ("cat btb: jump to far label", 3, 6),
    ("cat jump loop abort", 4, 7),
    ("cat pc stack pop: pop pcstk", 3, 6),
    ("cat rti", 5, 14),
    ("jump next #2", 3, 6),
    ("jump (db) 2 nop #2", 5, 6),
    ("if eq jump taken #2", 5, 9),
    ("if ne jump not taken #2", 6, 7),
    ("call/rts #2", 5, 14),
    ("call (db)/rts (db) #2", 9, 14),
    ("lcntr 4 loop of 1 #2", 6, 7),
    ("dm+pm dual read #2", 2, 3),
    ("cat sreg change: mode2 write then nop #2", 4, 5),
    ("cat dag load: i2 then dm read #2", 3, 5),
    ("cat dag load: m2 then dm read #2", 3, 5),
    ("cat dag load: i2 reg move then dm read #2", 4, 6),
    ("cat conditional branch: if eq jump (db) taken #2", 7, 9),
    ("cat pc stack pop: rts right after call #2", 6, 15),
    ("cat btb: jump to far label #2", 3, 6),
    ("cat jump loop abort #2", 4, 7),
    ("cat pc stack pop: pop pcstk #2", 3, 6),
    ("cat rti #2", 5, 14),
];

/// ADSP-21571 (SHARC+) cycle-accurate simulator, both passes (`cat rti #2` is left out: the
/// second `RTI` of the probe leaves the SHARC+ core in a state where the result is not stored).
/// NOT MODELLED: `docs/research/sharc-stall-probes.md` gives the cause of each row.
const KNOWN_21571: [(&str, u32, u32); 56] = [
    ("jump next", 3, 9),
    ("jump (db) 2 nop", 5, 9),
    ("if eq jump taken", 5, 16),
    ("if ne jump not taken", 6, 11),
    ("call/rts", 5, 23),
    ("call (db)/rts (db)", 9, 23),
    ("lcntr 4 loop of 1", 6, 17),
    ("dm+pm dual read", 2, 3),
    ("cat astat: comp then astat read", 4, 5),
    ("cat astat: alu then astat read", 3, 4),
    ("cat sysreg read: mode1", 2, 3),
    ("cat sreg change: ustat1 write then read", 4, 5),
    ("cat sreg change: mode2 write then nop", 4, 9),
    ("cat dag load: i2 reg move then dm read", 4, 8),
    ("cat float mul fixed: fmul then mul", 3, 4),
    ("cat cond store load: store then load", 5, 6),
    ("cat iop read", 2, 5),
    ("cat iop write", 3, 10),
    ("cat external memory: l2 read", 2, 11),
    ("cat external memory: l2 write", 2, 6),
    ("cat flag: flags write then flag jump", 6, 12),
    ("cat jump inside loop", 14, 40),
    ("cat conditional branch: if eq jump (db) taken", 7, 16),
    ("cat pc stack pop: rts right after call", 6, 24),
    ("cat btb: jump to far label", 3, 9),
    ("cat lr: pcstk read", 2, 3),
    ("cat lr: lcntr read", 2, 3),
    ("cat jump loop abort", 4, 13),
    ("cat pc stack pop: pop pcstk", 3, 9),
    ("cat rti", 5, 23),
    ("jump next #2", 3, 5),
    ("if eq jump taken #2", 5, 7),
    ("call/rts #2", 5, 22),
    ("call (db)/rts (db) #2", 9, 22),
    ("lcntr 4 loop of 1 #2", 6, 17),
    ("dm+pm dual read #2", 2, 3),
    ("cat astat: comp then astat read #2", 4, 5),
    ("cat astat: alu then astat read #2", 3, 4),
    ("cat sysreg read: mode1 #2", 2, 3),
    ("cat sreg change: ustat1 write then read #2", 4, 5),
    ("cat sreg change: mode2 write then nop #2", 4, 9),
    ("cat dag load: i2 reg move then dm read #2", 4, 8),
    ("cat float mul fixed: fmul then mul #2", 3, 4),
    ("cat cond store load: store then load #2", 5, 6),
    ("cat iop read #2", 2, 5),
    ("cat iop write #2", 3, 10),
    ("cat external memory: l2 read #2", 2, 11),
    ("cat external memory: l2 write #2", 2, 6),
    ("cat flag: flags write then flag jump #2", 6, 12),
    ("cat jump inside loop #2", 14, 40),
    ("cat pc stack pop: rts right after call #2", 6, 22),
    ("cat btb: jump to far label #2", 3, 5),
    ("cat lr: pcstk read #2", 2, 3),
    ("cat lr: lcntr read #2", 2, 3),
    ("cat jump loop abort #2", 4, 18),
    ("cat pc stack pop: pop pcstk #2", 3, 9),
];

fn as_refs(v: &[(String, u32, u32)]) -> Vec<(&str, u32, u32)> {
    v.iter().map(|d| (d.0.as_str(), d.1, d.2)).collect()
}

#[test]
fn model_cycle_counts_differ_from_the_21489_simulator_exactly_where_pinned() {
    let got = diffs(FIXTURE, MEASURED, NAMES, false);
    assert_eq!(as_refs(&got), KNOWN_21489, "differences changed");
}

#[test]
fn model_cycle_counts_differ_from_the_21571_simulator_exactly_where_pinned() {
    let got: Vec<_> = diffs(FIXTURE21, MEASURED21, NAMES21, true)
        .into_iter()
        .filter(|d| d.0 != "cat rti #2")
        .collect();
    assert_eq!(as_refs(&got), KNOWN_21571, "differences changed");
}

#[test]
fn sequences_without_branches_or_memory_stalls_count_like_the_simulator() {
    for (fx, me, na, plus) in [
        (FIXTURE, MEASURED, NAMES, false),
        (FIXTURE21, MEASURED21, NAMES21, true),
    ] {
        let names: Vec<String> = diffs(fx, me, na, plus).into_iter().map(|d| d.0).collect();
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
}

/// The 21571 jump costs: cold (first pass, branch target buffer empty) and warm (second pass).
/// VERIFIED values from `cycle21_measured.txt`; the word is the sequence cycles plus 1 (the
/// second `EMUCLK` read). The model has 1 cycle per instruction.
#[test]
fn the_21571_branch_costs_are_cold_and_warm_pinned() {
    let want = measured(MEASURED21);
    let names = case_names(NAMES21);
    let at = |n: &str| names.iter().position(|x| *x == n).map(|i| want[i]).unwrap();
    assert_eq!((at("jump next"), at("jump next #2")), (9, 5));
    assert_eq!((at("call/rts"), at("call/rts #2")), (23, 22));
    assert_eq!((at("if eq jump taken"), at("if eq jump taken #2")), (16, 7));
}

/// ADSP-21489 rows that still differ with the opt-in cycle costs on (`cycle_costs.rs`): the flag stall
/// after `COMP` (+1), the loop set-up of a one-instruction loop (+1), the cold-pass `PM` read and
/// dual read (+1 each), the `MODE2` write (+1) and the DAG register loads (+2). Branches, calls,
/// returns, `RTI`, `POP PCSTK` and the warm dual read now agree exactly.
const COSTED_21489: [(&str, u32, u32); 18] = [
    ("if eq jump taken", 8, 9),
    ("if ne jump not taken", 6, 7),
    ("lcntr 4 loop of 1", 6, 7),
    ("pm read", 2, 3),
    ("dm+pm dual read", 3, 4),
    ("cat sreg change: mode2 write then nop", 4, 5),
    ("cat dag load: i2 then dm read", 3, 5),
    ("cat dag load: m2 then dm read", 3, 5),
    ("cat dag load: i2 reg move then dm read", 4, 6),
    ("cat conditional branch: if eq jump (db) taken", 8, 9),
    ("if eq jump taken #2", 8, 9),
    ("if ne jump not taken #2", 6, 7),
    ("lcntr 4 loop of 1 #2", 6, 7),
    ("cat sreg change: mode2 write then nop #2", 4, 5),
    ("cat dag load: i2 then dm read #2", 3, 5),
    ("cat dag load: m2 then dm read #2", 3, 5),
    ("cat dag load: i2 reg move then dm read #2", 4, 6),
    ("cat conditional branch: if eq jump (db) taken #2", 8, 9),
];

/// ADSP-21571 rows that still differ with the costs on. The warm second pass of `jump`, `jump (db)`,
/// `call/rts`, `call (db)/rts (db)` and the dual read agree; the first (cold) pass is 4 (jump) or 1
/// (call/rts) cycles above the model, and every IOP, L2, flag, mode, DAG and loop cost stays open.
const COSTED_21571: [(&str, u32, u32); 45] = [
    ("jump next", 5, 9),
    ("jump (db) 2 nop", 5, 9),
    ("if eq jump taken", 7, 16),
    ("if ne jump not taken", 6, 11),
    ("call/rts", 22, 23),
    ("call (db)/rts (db)", 22, 23),
    ("cat astat: comp then astat read", 4, 5),
    ("cat astat: alu then astat read", 3, 4),
    ("cat sysreg read: mode1", 2, 3),
    ("cat sreg change: ustat1 write then read", 4, 5),
    ("cat sreg change: mode2 write then nop", 4, 9),
    ("cat dag load: i2 reg move then dm read", 4, 8),
    ("cat float mul fixed: fmul then mul", 3, 4),
    ("cat cond store load: store then load", 5, 6),
    ("cat iop read", 2, 5),
    ("cat iop write", 3, 10),
    ("cat external memory: l2 read", 2, 11),
    ("cat external memory: l2 write", 2, 6),
    ("cat flag: flags write then flag jump", 6, 12),
    ("cat jump inside loop", 22, 40),
    ("cat conditional branch: if eq jump (db) taken", 7, 16),
    ("cat pc stack pop: rts right after call", 23, 24),
    ("cat btb: jump to far label", 5, 9),
    ("cat lr: pcstk read", 2, 3),
    ("cat lr: lcntr read", 2, 3),
    ("cat jump loop abort", 6, 13),
    ("cat rti", 22, 23),
    ("cat astat: comp then astat read #2", 4, 5),
    ("cat astat: alu then astat read #2", 3, 4),
    ("cat sysreg read: mode1 #2", 2, 3),
    ("cat sreg change: ustat1 write then read #2", 4, 5),
    ("cat sreg change: mode2 write then nop #2", 4, 9),
    ("cat dag load: i2 reg move then dm read #2", 4, 8),
    ("cat float mul fixed: fmul then mul #2", 3, 4),
    ("cat cond store load: store then load #2", 5, 6),
    ("cat iop read #2", 2, 5),
    ("cat iop write #2", 3, 10),
    ("cat external memory: l2 read #2", 2, 11),
    ("cat external memory: l2 write #2", 2, 6),
    ("cat flag: flags write then flag jump #2", 6, 12),
    ("cat jump inside loop #2", 22, 40),
    ("cat pc stack pop: rts right after call #2", 23, 22),
    ("cat lr: pcstk read #2", 2, 3),
    ("cat lr: lcntr read #2", 2, 3),
    ("cat jump loop abort #2", 6, 18),
];

#[test]
fn with_the_costs_on_the_21489_differs_only_in_the_pinned_rows() {
    let got = diffs_with(FIXTURE, MEASURED, NAMES, false, true);
    assert_eq!(as_refs(&got), COSTED_21489, "costed differences changed");
}

#[test]
fn with_the_costs_on_the_21571_differs_only_in_the_pinned_rows() {
    let got: Vec<_> = diffs_with(FIXTURE21, MEASURED21, NAMES21, true, true)
        .into_iter()
        .filter(|d| d.0 != "cat rti #2")
        .collect();
    assert_eq!(as_refs(&got), COSTED_21571, "costed differences changed");
}

/// The branch rows the costs close: each agrees with the simulator once they are on, on both
/// targets in the warm pass (21571) and on both passes (21489).
#[test]
fn the_costs_close_the_branch_call_return_and_warm_dual_read_rows() {
    let closed = [
        "jump next",
        "jump (db) 2 nop",
        "call/rts",
        "call (db)/rts (db)",
        "cat rti",
        "cat pc stack pop: pop pcstk",
        "cat btb: jump to far label",
        "cat jump inside loop",
        "cat jump loop abort",
    ];
    for (fx, me, na, plus, suffix) in [
        (FIXTURE, MEASURED, NAMES, false, ["", " #2"]),
        (FIXTURE21, MEASURED21, NAMES21, true, [" #2", " #2"]),
    ] {
        let off: Vec<String> = diffs_with(fx, me, na, plus, false)
            .into_iter()
            .map(|d| d.0)
            .collect();
        let on: Vec<String> = diffs_with(fx, me, na, plus, true)
            .into_iter()
            .map(|d| d.0)
            .collect();
        for name in closed {
            for sfx in suffix {
                let n = format!("{name}{sfx}");
                if plus && (name.starts_with("cat jump") || n == "cat rti #2") {
                    continue; // 21571 loop jumps stay open (COSTED_21571); `rti #2` is not stored
                }
                if off.contains(&n) {
                    assert!(!on.contains(&n), "{n} should agree with the costs on");
                }
            }
        }
    }
    // and it was open before: the model without the costs differs on the 21489 `call/rts`
    assert!(diffs(FIXTURE, MEASURED, NAMES, false)
        .iter()
        .any(|d| d.0 == "call/rts"));
}
