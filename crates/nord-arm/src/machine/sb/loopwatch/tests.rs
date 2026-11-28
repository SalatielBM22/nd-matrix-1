//! OWNER: W3-LOOP (tests). Whole ticks of the stage-2 loop-watch against `Machine::run_tick_idle`
//! (the v1 path, the oracle): same stop, same final state, same accounting, on the idle programs
//! of W1-IDLE, with a patch between ticks and under each mutant of `loopwatch.rs`.

use super::*;
use crate::machine::layout::Layout;
use crate::machine::sb::idle::progs::{self, machine, Tail, SPIN1, WFI};
use crate::machine::sb::mutants::with;
use crate::machine::sb::testkit::{fuzz_cases, fuzz_seed, snapshot, Rng};
use crate::machine::sb::SbConfig;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// The result of one tick on both paths.
struct Pair {
    v1: Machine,
    v2: Machine,
    stop: Stop,
    s2: IdleStats,
    c: WatchCounters,
}

fn tier() -> SbState {
    SbState {
        cfg: SbConfig::on(),
        ..SbState::default()
    }
}

/// `budget` instructions of one tick through `run_tick_idle` and through the stage-2 tick on
/// copies of `m` (`sb` carries the traces from tick to tick); the same stop and final state.
fn tick_pair(m: &Machine, sb: &mut SbState, budget: u64, what: &str) -> Pair {
    let (mut v1, mut v2) = (m.clone(), m.clone());
    let (mut s1, mut s2) = (IdleStats::default(), IdleStats::default());
    let mut c = WatchCounters::default();
    let stop1 = v1.run_tick_idle(budget, &mut s1);
    let stop2 = run_tick_idle_v2_counted(&mut v2, sb, budget, &mut s2, &mut c);
    assert_eq!(stop1, stop2, "{what}: stop");
    let fault = if let Stop::Fault(f) = stop1 {
        Some(f)
    } else {
        None
    };
    let (mut a, mut b) = (snapshot(&v1, fault), snapshot(&v2, fault));
    // the probe scratch flag is no state (`idle/diff.rs`)
    (a.impure, b.impure) = (false, false);
    assert_eq!(a.diff(&b), None, "{what}: final state");
    assert!(
        !v2.bus.probing && !sb.watch.armed && !sb.watch.hit,
        "{what}: probe state left on"
    );
    if stop1 == Stop::Budget {
        assert_eq!(
            s2.executed + s2.skipped,
            budget,
            "{what}: accounting {s2:?}"
        );
    }
    Pair {
        v1,
        v2,
        stop: stop1,
        s2,
        c,
    }
}

#[test]
fn without_the_tier_the_tick_is_stage_one() {
    for code in [
        &[0xEE07_0F90u32, 0xE281_1001, 0xEAFF_FFFE][..],
        &[0xE351_0000, 0x01A0_2002, 0xEAFF_FFFC][..],
    ] {
        let (mut a, mut b) = (machine(code), machine(code));
        let (mut sa, mut sb) = (IdleStats::default(), IdleStats::default());
        let ra = run_tick_idle_v2(&mut a, &mut SbState::default(), 10_000, &mut sa);
        let rb = b.run_tick_idle(10_000, &mut sb);
        assert_eq!((ra, sa), (rb, sb));
        assert_eq!(
            (a.wfi, a.cpu.insns, a.state_hash()),
            (b.wfi, b.cpu.insns, b.state_hash())
        );
    }
}

/// The six idle programs of `machine/idle.rs`, through the watch.
pub(in crate::machine::sb) fn idle_programs() {
    // a pure loop is skipped by a window, a counting loop is not
    let pure = machine(&[0xE351_0000, 0x01A0_2002, 0xEAFF_FFFC]);
    let p = tick_pair(&pure, &mut tier(), 100_001, "pure loop");
    assert!(
        p.s2.skips >= 1 && p.s2.skipped > 99_000 && p.s2.executed < 1_000,
        "{:?} {:?}",
        p.s2,
        p.c
    );
    let p = tick_pair(
        &machine(&[0xE280_0001, 0xEAFF_FFFD]),
        &mut tier(),
        10_000,
        "counting loop",
    );
    assert_eq!((p.s2.skipped, p.v2.reg(0)), (0, 5_000));
    // an idempotent store is skipped, a counter in memory is not
    let store = machine(&[0xE3A0_1A02, 0xE581_0000, 0xEAFF_FFFD]);
    let p = tick_pair(&store, &mut tier(), 10_000, "idempotent store");
    assert!(p.s2.skipped > 9_000, "{:?}", p.s2);
    let code = [
        0xE3A0_1A02,
        0xE591_0000,
        0xE280_0001,
        0xE581_0000,
        0xEAFF_FFFB,
    ];
    let p = tick_pair(&machine(&code), &mut tier(), 10_000, "memory counter");
    assert_eq!(p.s2.skipped, 0);
    // a device poll is never skipped, and the window ends on the impurity
    let dev = machine(&[0xE3A0_1206, 0xE591_0000, 0xEAFF_FFFD]);
    let p = tick_pair(&dev, &mut tier(), 5_000, "device poll");
    assert_eq!(p.s2.skipped, 0);
    assert!(p.v2.bus.device_reads > 1_000 && p.v2.bus.device_reads == p.v1.bus.device_reads);
    assert!(p.c.impure >= 1, "{:?}", p.c);
    // WFI ends the tick
    let p = tick_pair(&machine(&[WFI, SPIN1]), &mut tier(), 200_000, "wfi");
    assert_eq!(
        (p.s2.wfi, p.s2.skipped, p.v2.cpu.insns),
        (1, 199_999, 200_000)
    );
    let p = tick_pair(
        &machine(&[WFI, 0xE281_1001, SPIN1]),
        &mut tier(),
        10_000,
        "wfi then add",
    );
    assert_eq!((p.v2.wfi, p.v2.reg(1)), (1, 0));
}

#[test]
fn the_six_idle_programs_end_in_the_same_state_through_the_watch() {
    idle_programs();
}

/// Generated programs: counting stretches then an idle or a non-idle tail, whole ticks. Returns
/// `(idle tails skipped, instructions skipped, windows opened)`.
pub(super) fn generated(cases: u64) -> (u64, u64, u64) {
    let mut rng = Rng::new(0x0057_A6E2 ^ fuzz_seed());
    let (mut forced, mut skipped, mut windows) = (0u64, 0u64, 0u64);
    for i in 0..cases {
        let prog = progs::random_prog(&mut rng, i);
        let what = format!(
            "program {i} {:?} budget {} work {}",
            prog.tail, prog.budget, prog.work
        );
        let p = tick_pair(&machine(&prog.code), &mut tier(), prog.budget, &what);
        assert_eq!(p.stop, Stop::Budget, "{what}");
        match prog.tail {
            Tail::Device => assert_eq!(p.s2.skipped, 0, "{what}: a device poll is never idle"),
            Tail::Wfi if prog.budget > prog.work + 2 => {
                assert_eq!((p.v1.wfi, p.v2.wfi), (1, 1), "{what}")
            }
            _ => {}
        }
        if prog.must_skip && p.s2.skips >= 1 {
            forced += 1;
        }
        skipped += p.s2.skipped;
        windows += p.c.windows;
    }
    (forced, skipped, windows)
}

#[test]
fn generated_programs_end_in_the_same_tick_state_and_the_watch_finds_the_loops() {
    let cases = fuzz_cases(120).max(120);
    let (forced, skipped, windows) = generated(cases);
    assert!(windows >= cases / 2, "windows opened: {windows}");
    assert!(forced >= 20, "idle tails the watch skipped: {forced}");
    assert!(skipped > 1_000_000, "skipped instructions: {skipped}");
}

#[test]
fn a_counted_loop_opens_no_window_and_a_poll_loop_does() {
    // r4 = 0x9FC00 ; nop ; top: subs r4,r4,#1 ; bne top ; b .   (the first 64-instruction slice
    // ends on `top`, where the loop trace starts)
    let counted = [0xE3A0_49FF, 0xE1A0_0000, 0xE254_4001, 0x1AFF_FFFD, SPIN1];
    let p = tick_pair(&machine(&counted), &mut tier(), 30_000, "counted");
    assert!(p.c.counted >= 1, "{:?}", p.c);
    // mov r10,#0x2000 ; top: ldr r5,[r10] ; cmp r5,#0 ; beq top ; b .   (RAM, zero)
    let poll = [0xE3A0_AA02, 0xE59A_5000, 0xE355_0000, 0x0AFF_FFFC, SPIN1];
    let p = tick_pair(&machine(&poll), &mut tier(), 50_000, "poll");
    assert!(
        p.s2.skips >= 1 && p.s2.skipped > 40_000,
        "{:?} {:?}",
        p.s2,
        p.c
    );
    assert!(p.c.poll >= 1, "{:?}", p.c);
}

#[test]
fn a_patch_made_by_the_interrupt_handler_reaches_the_traces_of_the_next_tick() {
    // top: cmp r1,#0 ; moveq r2,r2 ; b top (idle); the handler rewrites word 1 to `addeq r2,r2,#1`
    let handler = 0xC000_0400;
    let mut m = machine(&[0xE351_0000, 0x01A0_2002, 0xEAFF_FFFC]);
    for (i, w) in [0xE587_6000u32, 0xE12F_FF1E].iter().enumerate() {
        m.bus.mem.write32(handler + 4 * i as u32, *w); // str r6,[r7] ; bx lr
    }
    m.write32(Layout::V166.irq_table + 4 * TIMER_IRQ, handler);
    (m.cpu.r[6], m.cpu.r[7], m.cpu.r[13]) = (0x0282_2001, 0xC000_0004, 0x7000_8000);
    let mut sb = tier();
    let mut first = tick_pair(&m, &mut sb, 20_000, "tick 1");
    assert!(first.s2.skipped > 15_000, "{:?}", first.s2);
    assert_eq!(
        first.v2.bus.mem.read32(0xC000_0004),
        0x0282_2001,
        "the handler patched the loop"
    );
    // tick 2 starts from the state tick 1 left (the two paths agree on it); the traces of tick 1
    // are still cached and must not run the old word
    let second = tick_pair(&first.v1, &mut sb, 20_000, "tick 2");
    assert_eq!(
        second.s2.skipped, 0,
        "the loop is no longer idle: {:?}",
        second.s2
    );
    assert!(
        second.v2.reg(2) > 1_000,
        "the new code ran: r2 = {}",
        second.v2.reg(2)
    );
}

/// The suites a mutant of the watch must fail.
type Suite = (&'static str, fn());

/// The generated-program suite at its fixed size (a mutant must fail it).
pub(in crate::machine::sb) fn generated_suite() {
    generated(60);
}

const SUITES: [Suite; 2] = [
    ("idle programs", idle_programs),
    ("generated programs", generated_suite),
];

#[test]
fn every_mutant_of_the_watch_is_killed_by_the_tick_comparison() {
    for (id, name) in MUTANTS {
        let killed = SUITES
            .iter()
            .any(|(_, run)| catch_unwind(AssertUnwindSafe(|| with(*id, run))).is_err());
        assert!(killed, "mutant {id} survived: {name}");
    }
    assert_eq!(crate::machine::sb::mutants::active(), None);
    let mut ids: Vec<u32> = MUTANTS.iter().map(|m| m.0).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), MUTANTS.len());
    assert!(ids.iter().all(|id| (647..=649).contains(id)));
}

#[test]
fn the_mutant_registry_lists_exactly_the_sites_of_this_package() {
    use crate::machine::sb::loopshape::MUTANTS as SHAPE;
    let mut own: Vec<(u32, &str)> = SHAPE.iter().chain(MUTANTS.iter()).copied().collect();
    own.sort_unstable();
    let mut registered: Vec<(u32, &str)> = crate::machine::sb::mutants::MUTANTS
        .iter()
        .copied()
        .filter(|m| (640..=649).contains(&m.0))
        .collect();
    registered.sort_unstable();
    assert_eq!(own, registered);
    assert_eq!(own.len(), 10);
}
