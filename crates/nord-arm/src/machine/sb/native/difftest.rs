//! OWNER: W3-NINT. Tier 3 against tier 2 against tier 0, end to end: programs through the tier
//! driver (`run_sb_full`) with `SbConfig::native` and the real `NativeBackend`.
//!
//! * Where the product gate (`native::available`) is closed, `native: true` with no backend runs
//!   exactly like the interpreter ([`the_closed_gate_runs_the_interpreter`]); the other tests
//!   use `NativeBackend::for_evidence`, which needs only a host that passes the executable-memory
//!   probe, so the CI run of every OS produces the evidence a target needs to join
//!   `NATIVE_TARGET_PROVEN`. On a host without executable memory they assert the fallback.
//! * The programs are the seeded ones of `testgen`; each runs on T0 (`Cpu::step`), on tier 2 and
//!   on tier 3 with the same budget, `HOT` and stop addresses, and the whole `Snapshot` (CPU,
//!   `bus.pc`, memory hash, device counters, messages, auto-mapped pages), the instruction count
//!   and the stop reason are compared. Tier 3 is also compared with tier 2 directly, so a
//!   failure names the tier that moved.
//! * The sweep is not vacuous: the driver's counters (`native_enters`, `native_slow_exits`) show
//!   native traces ran, left for the interpreter and ran again.
//! * The backend mutants `896..=899` ([`MUTANTS`]) are killed by the sweep and the unit checks of
//!   `backend.rs`; the access-order mutants `894` and `895` by `difftest_log.rs`.

use super::backend::{attach_with, Attach, NativeBackend};
use crate::machine::sb::config::SbConfig;
use crate::machine::sb::run::run_sb_full;
use crate::machine::sb::testgen::{machine_with, random_program, tiny_loop, CODE};
use crate::machine::sb::testkit::{fuzz_cases, fuzz_seed, snapshot, Rng, Snapshot};
use crate::machine::sb::SbState;
use crate::machine::Stop;
use std::collections::BTreeSet;

/// `(id, name)` of the mutants of W3-NINT: the backend's (`896..=899`) and the two memory
/// lowerer order sites (`894`, `895`, killed by `difftest_log.rs`).
pub(crate) const MUTANTS: &[(u32, &str)] = &[
    (894, "native mem: stm stores the highest register first"),
    (895, "native mem: strd stores the high word first"),
    (896, "native backend: bus.pc is not set after a static exit"),
    (
        897,
        "native backend: the fault of the stepped instruction is dropped",
    ),
    (898, "native backend: the loop limit is unbounded"),
    (899, "native backend: a run is not refused while probing"),
];

/// Which tier runs the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    /// `Cpu::step`, no cache.
    T0,
    /// The trace tier (`SbConfig::on()`), no backend.
    T2,
    /// The trace tier with the native backend (`for_evidence`).
    T3,
    /// `native: true` with the product gate: a backend only where `available()`.
    T3Gated,
}

/// What a run left behind, with the driver's counters.
#[derive(Debug)]
pub(crate) struct Out {
    pub snap: Snapshot,
    pub n: u64,
    pub why: Stop,
    pub native_enters: u64,
    pub native_slow_exits: u64,
    pub native_traces: usize,
    /// The uop kinds of the traces that run natively.
    pub native_kinds: BTreeSet<u8>,
    /// Whether the trace built at the first instruction runs natively (`None`: none was built).
    pub entry_native: Option<bool>,
}

/// The state of `tier` with trace formation after `hot` dispatches.
fn state(tier: Tier, hot: u16) -> SbState {
    let mut sb = SbState {
        cfg: SbConfig {
            hot,
            native: matches!(tier, Tier::T3 | Tier::T3Gated),
            ..SbConfig::on()
        },
        ..SbState::default()
    };
    match tier {
        Tier::T3 => assert_eq!(
            attach_with(&mut sb, NativeBackend::for_evidence) == Attach::Native,
            super::host_runs_native()
        ),
        Tier::T3Gated => {
            super::backend::attach(&mut sb);
        }
        _ => {}
    }
    sb
}

/// Run `words` (seeded as `testgen::machine_with`) for `budget` instructions.
pub(crate) fn run(
    tier: Tier,
    hot: u16,
    words: &[u32],
    seed: u64,
    budget: u64,
    until: u32,
    stop_pc: Option<u32>,
) -> Out {
    let mut m = machine_with(words, seed, tier != Tier::T0);
    let mut sb = state(tier, hot);
    let (n, why) = if tier == Tier::T0 {
        m.run(budget, until, stop_pc)
    } else {
        run_sb_full(&mut m, &mut sb, budget, until, stop_pc)
    };
    let fault = if let Stop::Fault(f) = why {
        Some(f)
    } else {
        None
    };
    Out {
        snap: snapshot(&m, fault),
        n,
        why,
        native_enters: sb.stats.native_enters,
        native_slow_exits: sb.stats.native_slow_exits,
        entry_native: sb
            .cache
            .lookup(CODE)
            .map(|id| sb.cache.get(id).native != crate::machine::sb::NO_SB),
        native_kinds: sb
            .cache
            .iter_live()
            .filter(|(_, t)| t.native != crate::machine::sb::NO_SB)
            .flat_map(|(_, t)| t.uops.iter().map(|u| u.kind))
            .collect(),
        native_traces: sb
            .cache
            .iter_live()
            .filter(|(_, t)| t.native != crate::machine::sb::NO_SB)
            .count(),
    }
}

/// `got` against `want`: the instruction count and stop reason, then the whole snapshot.
fn same(what: &str, want: &Out, got: &Out) -> Result<(), String> {
    if (want.n, want.why) != (got.n, got.why) {
        return Err(format!(
            "{what}: ran {} insns and stopped with {:?}; the reference ran {} and {:?}",
            got.n, got.why, want.n, want.why
        ));
    }
    match want.snap.diff(&got.snap) {
        Some(d) => Err(format!("{what} after {} insns: {d}", got.n)),
        None => Ok(()),
    }
}

/// What the native sweeps counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    pub cases: u64,
    pub native_enters: u64,
    pub native_slow_exits: u64,
    pub native_traces: u64,
    pub insns: u64,
    /// The uop kinds that ran in native traces over the whole sweep.
    pub kinds: BTreeSet<u8>,
}

/// One program on every tier: T3 equals T0 and T2 on the whole outcome. `Err` names the tier pair
/// and the first difference.
pub(crate) fn case(
    words: &[u32],
    seed: u64,
    hot: u16,
    budget: u64,
    until: u32,
    stop_pc: Option<u32>,
    tally: &mut Tally,
) -> Result<(), String> {
    let t0 = run(Tier::T0, hot, words, seed, budget, until, stop_pc);
    let t2 = run(Tier::T2, hot, words, seed, budget, until, stop_pc);
    let t3 = run(Tier::T3, hot, words, seed, budget, until, stop_pc);
    same("T2 against T0", &t0, &t2)?;
    same("T3 against T0", &t0, &t3)?;
    same("T3 against T2", &t2, &t3)?;
    tally.cases += 1;
    tally.native_enters += t3.native_enters;
    tally.native_slow_exits += t3.native_slow_exits;
    tally.native_traces += t3.native_traces as u64;
    tally.insns += t3.n;
    tally.kinds.extend(t3.native_kinds.iter().copied());
    Ok(())
}

/// The seeded sweep: `cases` random programs, each with a budget of 1 to 400 instructions and
/// `HOT` in {0, 1, 24}.
pub(crate) fn sweep(seed: u64, cases: u64) -> Result<Tally, String> {
    let mut tally = Tally::default();
    for i in 0..cases {
        let mut rng = Rng::new(seed ^ i.wrapping_mul(0x9E37_79B9));
        let words = random_program(&mut rng, 64);
        let budget = 1 + u64::from(rng.below(400));
        let hot = [0, 1, 24][(i % 3) as usize];
        case(&words, i, hot, budget, 0, None, &mut tally)
            .map_err(|e| format!("program {i} (seed {seed:#x}) hot {hot} budget {budget}: {e}"))?;
    }
    Ok(tally)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::sb::mutants;
    use crate::machine::sb::native::host_runs_native;

    /// `true` when the host runs native code; else asserts the fallback and says why the test
    /// has nothing to compare.
    fn evidence_host() -> bool {
        if !host_runs_native() {
            println!("skipped: this host cannot run native code (the fallback is asserted)");
            super::super::emit::testing::assert_fallback();
        }
        host_runs_native()
    }

    #[test]
    fn the_closed_gate_runs_the_interpreter() {
        for case_no in 0..20u64 {
            let words = random_program(&mut Rng::new((case_no + 100) << 1), 64);
            let t0 = run(Tier::T0, 0, &words, case_no, 200, 0, None);
            let gated = run(Tier::T3Gated, 0, &words, case_no, 200, 0, None);
            same("the gated tier 3", &t0, &gated).unwrap();
            assert_eq!(
                gated.native_enters > 0 || gated.native_traces > 0,
                gated.native_enters > 0 && super::super::available(),
                "no backend, no native entries"
            );
            if !super::super::available() {
                assert_eq!((gated.native_enters, gated.native_traces), (0, 0));
            }
        }
    }

    #[test]
    fn an_armed_watch_keeps_native_code_out_and_the_result_equals_tier_2() {
        use crate::machine::sb::run::run_fast;
        use crate::machine::sb::Watch;
        if !evidence_host() {
            return;
        }
        let mut seen = Vec::new();
        for tier in [Tier::T2, Tier::T3] {
            let mut m = machine_with(&tiny_loop(), 7, true);
            let mut sb = state(tier, 0);
            sb.watch = Watch {
                armed: true,
                hit: false,
                pc: CODE + 24,
            };
            let fault = run_fast(&mut m, &mut sb, 100, 0, u32::MAX);
            seen.push((snapshot(&m, fault), sb.watch.hit, sb.stats.native_enters));
        }
        assert_eq!(seen[0].0.diff(&seen[1].0), None);
        assert_eq!((seen[0].1, seen[1].1), (true, true), "the watch fired");
        assert_eq!(seen[1].2, 0, "an armed watch never enters native code");
    }

    #[test]
    fn the_machine_stays_send_with_the_native_feature() {
        fn is_send<T: Send>() {}
        is_send::<crate::machine::Machine>();
        is_send::<SbState>();
        is_send::<NativeBackend>();
    }

    #[test]
    fn native_equals_tier_2_and_the_interpreter_on_seeded_random_programs() {
        if !evidence_host() {
            return;
        }
        let t = sweep(fuzz_seed() ^ 0x3D17, fuzz_cases(60)).unwrap();
        println!("seeded sweep: {t:?}");
        assert!(
            t.native_traces >= t.cases / 2,
            "native traces were built: {t:?}"
        );
        assert!(t.native_enters >= 3 * t.cases, "native traces ran: {t:?}");
        assert!(
            t.native_slow_exits > 0,
            "native code left for the interpreter: {t:?}"
        );
        assert!(
            t.insns >= 50 * t.cases,
            "the programs ran long enough: {t:?}"
        );
    }

    #[test]
    fn every_budget_that_ends_inside_a_loop_agrees() {
        if !evidence_host() {
            return;
        }
        let words = tiny_loop();
        let mut t = Tally::default();
        for budget in 1..=60 {
            for hot in [0, 1] {
                case(&words, 7, hot, budget, 0, None, &mut t)
                    .unwrap_or_else(|e| panic!("hot {hot} budget {budget}: {e}"));
            }
        }
        assert!(t.native_enters > 100, "{t:?}");
    }

    #[test]
    fn until_and_stop_in_the_page_of_a_trace_keep_it_out_of_native_code() {
        if !evidence_host() {
            return;
        }
        let words = tiny_loop();
        let mut t = Tally::default();
        for (until, stop) in [
            (CODE + 12, None),
            (0, Some(CODE + 28)),
            (CODE + 4, Some(CODE + 8)),
            (CODE + 16, Some(CODE + 20)),
        ] {
            case(&words, 3, 0, 100, until, stop, &mut t).unwrap();
        }
        // I7: no trace of a page that holds `until` or `stop` is entered, native or not
        assert_eq!((t.cases, t.native_enters), (4, 0), "{t:?}");
        assert!(t.native_traces > 0, "the traces were compiled: {t:?}");
        // an address elsewhere does not keep the loop out of native code
        case(&words, 3, 0, 100, 0x4000_0000, Some(0x4000_0004), &mut t).unwrap();
        assert!(t.native_enters > 0, "{t:?}");
    }

    #[test]
    fn a_trace_that_starts_with_an_unsupported_uop_stays_on_tier_2_and_a_later_one_steps() {
        if !evidence_host() {
            return;
        }
        // swp r1,r2,[r3] ; b . : native code would leave at once, the trace stays on tier 2
        let only = [0xE103_1092, 0xEAFF_FFFE];
        let t3 = run(Tier::T3, 0, &only, 1, 50, 0, None);
        assert_eq!(
            t3.entry_native,
            Some(false),
            "the swp trace is not native: {t3:?}"
        );
        same(
            "the swp loop",
            &run(Tier::T0, 0, &only, 1, 50, 0, None),
            &t3,
        )
        .unwrap();
        // mov r0,#5 ; swp ; mov r0,#9 ; b . : the swp is stepped by the interpreter
        let later = [0xE3A0_0005, 0xE103_1092, 0xE3A0_0009, 0xEAFF_FFFE];
        let (t0, t3) = (
            run(Tier::T0, 0, &later, 1, 50, 0, None),
            run(Tier::T3, 0, &later, 1, 50, 0, None),
        );
        assert_eq!(t3.entry_native, Some(true), "{t3:?}");
        assert!(t3.native_slow_exits >= 1, "the swp was stepped: {t3:?}");
        same("the partly native trace", &t0, &t3).unwrap();
    }

    #[test]
    fn the_sweep_is_deterministic_per_seed() {
        if !evidence_host() {
            return;
        }
        assert_eq!(sweep(5, 6).unwrap(), sweep(5, 6).unwrap());
        assert_ne!(sweep(5, 6).unwrap(), sweep(6, 6).unwrap());
    }

    /// The mutants of the backend die in the sweep or in the unit check of `backend.rs`.
    fn backend_suite() -> Result<(), String> {
        sweep(0x600D, 12)?;
        let mut t = Tally::default();
        for budget in 1..=30 {
            case(&tiny_loop(), 7, 0, budget, 0, None, &mut t)?;
        }
        // a fault inside a stepped instruction: `swp` through an unmapped r3 does not fault, the
        // undefined word does
        let faulting = [0xE3A0_0005, 0xE7F0_00F0, 0xE3A0_0009, 0xEAFF_FFFE];
        case(&faulting, 2, 0, 50, 0, None, &mut t)?;
        super::super::backend_tests::probing_check()
    }

    #[test]
    fn every_backend_mutant_is_killed() {
        if !evidence_host() {
            return;
        }
        backend_suite().expect("the unmutated backend passes its own suite");
        let mut survivors = Vec::new();
        for &(id, name) in MUTANTS.iter().filter(|m| m.0 >= 896) {
            let killed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mutants::with(id, backend_suite)
            }))
            .map_or(true, |r| r.is_err());
            if !killed {
                survivors.push((id, name));
            }
        }
        assert!(survivors.is_empty(), "surviving mutants: {survivors:?}");
    }

    #[test]
    fn the_mutants_are_registered_once_inside_the_block_left_to_this_package() {
        let mut ours: Vec<(u32, &str)> = MUTANTS.to_vec();
        ours.sort_unstable();
        let mut registered: Vec<(u32, &str)> = mutants::MUTANTS
            .iter()
            .filter(|m| (894..=899).contains(&m.0))
            .copied()
            .collect();
        registered.sort_unstable();
        assert_eq!(registered, ours);
        assert!(mutants::active().is_none());
    }
}
