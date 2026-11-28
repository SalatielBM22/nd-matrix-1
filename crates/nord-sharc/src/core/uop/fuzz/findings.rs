//! What the fuzz found, each pinned to a reproduction that always runs.
//!
//! OWNER: W3-FUZZ. Both findings of the first round are resolved, and each test asserts the resolved
//! behaviour (the `NS4_FUZZ_STRICT` gate that recorded them while they stood is gone). Finding 1
//! was a defect of the harness, not of the engine; finding 2 was fixed in `lower/guard.rs`.
use super::checked::{pass_core, random_states};
use super::scenario::{run, Irq, Scenario, Step};
use super::shapes::straight;
use super::sieve::Fam;
use crate::core::support::CODE;
use crate::core::uop::config::{UopConfig, UopStats};
use crate::core::uop::verify::gen::Rng;
use crate::runner::uop_pass::arm_uop;

/// FINDING 1 (`irq_due`, found by `checked::random_states`, seed `0xac5df5d8fe2fe656`, state 1):
/// a fixed-point shift with an arithmetic exception followed by an instruction that faults, run
/// for 12 steps from a random state, left `irq.due == 0` in the interpreter's replay and
/// `u64::MAX` in the engine. ROOT CAUSE: `shadow_run` replayed `core.steps - steps0` steps, and a
/// faulting step is not a step of the core: the interpreter's step prologue had refreshed the
/// cached deadline `irq.due` (the exception had set it to 0) before the fault, the replay stopped
/// one step short and kept 0. The engine was right. FIX: `shadow_run` takes the fault of the engine
/// run and replays the faulting step too (`verify/shadow.rs`, test
/// `a_run_that_ends_in_a_fault_is_replayed_with_the_faulting_step`, which also runs the old
/// reference and shows the `irq_due` mismatch).
///
/// Reproduction: [`PROGRAM`] on a `pass_core` of [`SEED`], `random_states(c, 2, SEED, 12)`.
const PROGRAM: [u16; 19] = [
    0x023e, 0x0802, 0x000c, 0xcfbf, 0x0d04, 0x0000, 0x000c, 0x0c00, 0x0100, 0x0008, 0x0d05, 0x0000,
    0x0004, 0xc0bf, 0xc97f, 0xc3bf, 0xca7f, 0xcf3f, 0xcfa8,
];
/// Seed of finding 1.
const SEED: u64 = 0xac5d_f5d8_fe2f_e656;

#[test]
fn finding_1_a_run_that_ends_in_a_fault_after_an_exception_matches_its_replay() {
    let (mut c, cfg) = pass_core(&PROGRAM, SEED, false);
    c.pc = CODE;
    arm_uop(&mut c, UopConfig::default(), cfg.idle_pc).unwrap();
    assert_eq!(
        random_states(&mut c, 2, SEED, 12),
        2,
        "both states compared and equal"
    );
}

/// Fast steps (`steps_uop - steps_interp_uop`) between two counter snapshots.
fn fast_between(before: &UopStats, after: &UopStats) -> u64 {
    let d = after.since(before);
    d.steps_uop.saturating_sub(d.steps_interp_uop)
}

/// The verdict on the blocks that ran after the interrupt: `fast` steps of `left` steps that the
/// program had left (blocks of 3 steps, so the last one of a stretch may not fit).
fn ran_again(fast: u64, left: u64) -> Result<(), String> {
    if fast * 2 > left {
        Ok(())
    } else {
        Err(format!(
            "only {fast} of the {left} steps after the interrupt ran as uops"
        ))
    }
}

/// FINDING 2 (performance, `lower/guard.rs`, the `Window` row): after one interrupt had been
/// served, `irq.stall` stayed non-zero for the rest of the run, so the entry guard refused every
/// block and the engine ran the interpreter from then on. Exact, but the speed-up was lost for the
/// whole slice. FIXED: the row no longer reads `irq.stall` (it is the cumulative cycle offset,
/// see `docs/specs/sharc-uop.md` section 4). The case: 60 fast instructions in blocks of 3 steps,
/// one interrupt at cycle 10 served by a one-instruction `RTS` routine; the first slice ends a few
/// steps after the return, the second runs the remaining program.
#[test]
fn finding_2_blocks_run_again_after_the_first_interrupt() {
    let mut rng = Rng::new(7);
    let program = straight(&mut rng, &[Fam::Float, Fam::Fixed, Fam::Move], 60);
    let mut s = Scenario::new("finding-2", 7, program, 120);
    s.cfg = UopConfig {
        max_block_steps: 3,
        ..UopConfig::default()
    };
    s.irq = Some(Irq {
        at: vec![(10, 11)],
        isr: crate::core::uop::exec::h_flow::enc::rts(
            crate::core::uop::exec::h_flow::enc::TRUE,
            false,
            true,
        ),
    });
    s.plan = vec![Step::Run(16), Step::Run(44)];
    let r = run(&s).unwrap();
    assert!(r.run.diff.is_none(), "{:?}", r.run.diff);
    assert!(
        r.taken_first > 0,
        "the interrupt was served in the first slice"
    );
    let fast = fast_between(&r.first, &r.run.stats);
    eprintln!(
        "finding 2: {fast} of 44 steps after the interrupt ran as uops, window guard refused {}",
        r.run.stats.guard_fail[1]
    );
    assert_eq!(r.run.stats.guard_fail[1], 0, "{:?}", r.run.stats);
    ran_again(fast, 44).unwrap();
}

#[test]
fn the_verdict_on_blocks_after_an_interrupt_fails_an_engine_that_stopped() {
    assert!(ran_again(30, 44).is_ok());
    assert!(ran_again(22, 44).is_err(), "half is not more than half");
    // the old behaviour: every block refused after the first interrupt, nothing ran as a uop
    let e = ran_again(0, 44).unwrap_err();
    assert!(e.contains("only 0 of the 44"), "{e}");
    // a quirk of the counter helper: a reset that went backwards counts as nothing
    let (hi, lo) = (
        UopStats {
            steps_uop: 9,
            ..Default::default()
        },
        UopStats::default(),
    );
    assert_eq!(fast_between(&hi, &lo), 0);
}

#[test]
fn the_census_replays_equal_on_both_uop_engines_and_the_firmware_entry_skips_cleanly() {
    use crate::core::census::Engine;
    use crate::core::uop::verify::census::replay;
    use crate::core::uop::verify::lockstep::{firmware_lockstep, Outcome};
    for e in [Engine::Uop, Engine::UopChecked] {
        let n = replay(e).unwrap_or_else(|d| panic!("{e:?}: {d}"));
        // EMPIRICAL: 1,580 hardware-measured cases (design 6.8: `census_cases.txt` plus
        // `census_extra_cases.txt`); the same count as `verify::gen::census` reads. Whether the
        // engine ran fast uops in them is not observable from here (`run_cases_on` builds its own
        // cores): a temporary probe in `core/census.rs` saw fast uops in all 3,160 runs.
        assert_eq!(n, 1580, "{e:?}: {n} census cases compared");
    }
    // without the user firmware the lockstep reports Skipped instead of failing
    let out = firmware_lockstep(256).expect("the firmware lockstep found no difference");
    assert!(
        matches!(out, Outcome::Skipped(_) | Outcome::Done(_)),
        "{out:?}"
    );
}
