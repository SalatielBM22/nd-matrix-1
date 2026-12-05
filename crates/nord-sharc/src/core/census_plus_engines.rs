//! JIT and uop against the interpreter on the SHARC+ census and probe cases (bean `ns4-nide`).
//!
//! The five SHARC+ behaviours of `docs/research/sharc-plus-census.md` (dual-memory flag restore,
//! NaN products, `MODIFY` of I7 with `L = 0`, ASTAT/STKY loads, 12-bit shift counts) live in the
//! interpreter. A `plus` fixture runs each case on a `Core::sharc_plus` core; this replays the
//! cases of the three SHARC+ case files on every engine and compares the dumped state with the
//! interpreter's word for word, so an engine that lowers one of these instructions with the
//! 21489 rule fails here. The interpreter itself is checked against the simulator by
//! `census_regress.rs`.
use super::census::{run_cases_on, Engine};

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/census21_fixture.txt");
const FILES: [(&str, &str); 3] = [
    (
        "plus_cases",
        include_str!("../../../../docs/research/sharc-seq/plus_cases.txt"),
    ),
    (
        "plus_census_cases",
        include_str!("../../../../docs/research/sharc-seq/plus_census_cases.txt"),
    ),
    (
        "plus_probe_cases",
        include_str!("../../../../docs/research/sharc-seq/plus_probe_cases.txt"),
    ),
];

fn agrees(engine: Engine) {
    let (mut total, mut bad) = (0, Vec::new());
    for (name, cases) in FILES {
        let want = run_cases_on(Engine::Interp, FIXTURE, cases).unwrap();
        let got = run_cases_on(engine, FIXTURE, cases).unwrap();
        assert_eq!(want.lines().count(), got.lines().count(), "{name}");
        let heads: Vec<&str> = cases
            .lines()
            .filter_map(|l| l.split('|').next()?.split_whitespace().next())
            .filter(|t| !["scr", "plus", "code", "dm", "watch"].contains(t))
            .collect();
        for (k, (x, y)) in want.lines().zip(got.lines()).enumerate() {
            total += 1;
            if x != y {
                let words: Vec<String> = x
                    .split_whitespace()
                    .zip(y.split_whitespace())
                    .enumerate()
                    .filter(|(_, (p, q))| p != q)
                    .map(|(i, (p, q))| format!("w{i} {p}/{q}"))
                    .collect();
                bad.push(format!(
                    "{name} case {k} ({}): {}",
                    heads.get(k).unwrap_or(&"?"),
                    words.join(", ")
                ));
            }
        }
    }
    assert!(total >= 800, "{total} cases replayed");
    assert!(
        bad.is_empty(),
        "{} of {total} cases differ between the interpreter and {engine:?} (interpreter/engine):
{}",
        bad.len(),
        bad.iter().take(200).cloned().collect::<Vec<_>>().join(
            "
"
        )
    );
}

#[cfg(feature = "jit")]
#[test]
fn jit_equals_the_interpreter_on_the_sharc_plus_cases() {
    agrees(Engine::Jit);
}

#[cfg(feature = "uop-native")]
#[test]
fn the_native_uop_tier_equals_the_interpreter_on_the_sharc_plus_cases() {
    agrees(Engine::UopNative);
}

#[test]
fn uop_equals_the_interpreter_on_the_sharc_plus_cases() {
    agrees(Engine::Uop);
}

/// Every shift-immediate word of the SHARC+ case files that the AOT lowers natively gives, on a
/// SHARC+ core, the state the interpreter gives; the words the two cores read differently stay
/// interpreter items (`shift_imm_plus_differs`).
#[test]
fn the_aot_shift_lowering_equals_the_interpreter_on_a_sharc_plus_core() {
    use super::aot_lower::LoweredOp;
    use super::support::{core_with, CODE};
    let (mut seen, mut native) = (std::collections::BTreeSet::new(), 0);
    for (_, cases) in FILES {
        for line in cases.lines() {
            let Some(head) = line
                .split('|')
                .next()
                .and_then(|h| h.split_whitespace().next())
            else {
                continue;
            };
            let ok = head.len() % 4 == 0 && head.chars().all(|c| c.is_ascii_hexdigit());
            if !ok || head.len() > 12 || !seen.insert(head.to_string()) {
                continue;
            }
            let ps: Vec<u16> = (0..head.len() / 4)
                .map(|i| u16::from_str_radix(&head[4 * i..4 * i + 4], 16).unwrap_or(1))
                .collect();
            let probe = core_with(&ps);
            let (_, lowered, _) = probe.lower_insn(CODE);
            let Some(LoweredOp::Shift { op, n, x, ry }) = lowered else {
                continue;
            };
            native += 1;
            for seed in [0x8000_0001u32, 0x1234_5678, 0xFFFF_FFFF, 0] {
                let (mut want, mut got) = (core_with(&ps), core_with(&ps));
                for c in [&mut want, &mut got] {
                    c.sharc_plus = true;
                    c.r[usize::from(x)] = seed;
                }
                assert_eq!(want.step(), Ok(()));
                got.aot_shift(op, n, x, ry);
                got.pc = want.pc;
                got.steps = want.steps;
                assert_eq!(want.state_mismatch(&got), None, "{head} seed {seed:#x}");
            }
        }
    }
    assert!(native > 5, "{native} natively lowered shift words");
}

/// 33 nested `CALL`s (each to the next instruction), then 40 `RTS`: on a SHARC+ core the PC stack
/// keeps the first 30 return addresses, latches `SOVFI` as `IRPTL` bit 7 when it becomes full, and
/// the returns unwind from the 30th stored address (bean `ns4-nide`; the interpreter's rule is
/// VERIFIED on the 21571 simulator, `corefacts_measured.rs`).
fn overflow_program() -> Vec<u16> {
    let mut p = Vec::new();
    for _ in 0..33 {
        p.extend_from_slice(&[0x07BE, 0x0000, 0x0003]); // CALL (pc + 3)
    }
    p.extend(std::iter::repeat_n(0x0ABE, 40)); // RTS
    p.extend_from_slice(&[0x0001; 8]);
    p
}

/// The interpreter's run of [`overflow_program`] as the reference: 30 return addresses, `SOVFI`.
fn overflow_reference(steps: u64) -> super::Core {
    use super::support::core_with;
    let mut c = core_with(&overflow_program());
    c.sharc_plus = true;
    assert_eq!(c.run(steps), None);
    c
}

const OVERFLOW_STEPS: u64 = 33 + 40 + 8;

#[test]
fn the_interpreter_overflows_the_sharc_plus_pc_stack_at_thirty() {
    use super::support::core_with;
    let mut c = core_with(&overflow_program());
    c.sharc_plus = true;
    assert_eq!(c.run(33), None);
    assert_eq!(
        c.return_addresses().len(),
        30,
        "the lost pushes are dropped"
    );
    assert_eq!(c.read_ureg(0x7A) >> 7 & 1, 1, "SOVFI is IRPTL bit 7");
    assert_eq!(c.read_ureg(0x7A) >> 3 & 1, 0, "not the 21489 bit 3");
    let _ = overflow_reference(OVERFLOW_STEPS);
}

#[cfg(feature = "jit")]
#[test]
fn the_jit_overflows_the_sharc_plus_pc_stack_like_the_interpreter() {
    use super::support::core_with;
    let want = overflow_reference(OVERFLOW_STEPS);
    let mut got = core_with(&overflow_program());
    got.sharc_plus = true;
    assert_eq!(got.run_jit(OVERFLOW_STEPS), None);
    assert_eq!(want.state_mismatch(&got), None);
}

#[test]
fn the_uop_engine_overflows_the_sharc_plus_pc_stack_like_the_interpreter() {
    use super::support::{core_with, CODE};
    let want = overflow_reference(OVERFLOW_STEPS);
    let mut got = core_with(&overflow_program());
    got.sharc_plus = true;
    let end = CODE + overflow_program().len() as u32;
    got.enable_uop(super::UopConfig::default(), &[(CODE, end)])
        .unwrap();
    got.irq.due = u64::MAX;
    assert_eq!(got.run_uop(OVERFLOW_STEPS), None);
    assert!(got.uop_stats().blocks_run > 0, "blocks ran");
    assert_eq!(want.state_mismatch(&got), None);
}

#[test]
fn the_aot_engine_overflows_the_sharc_plus_pc_stack_like_the_interpreter() {
    use super::support::core_with;
    // calls and returns end an AOT block: the interpreter runs them, so this pins that the
    // SHARC+ core no longer short-circuits `run_aot`
    let want = overflow_reference(OVERFLOW_STEPS);
    let mut got = core_with(&overflow_program());
    got.sharc_plus = true;
    assert_eq!(got.run_aot(OVERFLOW_STEPS), None);
    assert_eq!(want.state_mismatch(&got), None);
}
