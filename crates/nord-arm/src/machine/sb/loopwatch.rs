//! OWNER: W3-LOOP. Idle skipping v2, stage 2: the trace loop-watch, and the v2 tick.
//!
//! Spec (`docs/specs/arm0-superblocks.md` section 5): with the tier on (`SbState::cfg.enabled`)
//! the tick of `Machine::run_tick_idle` is run through the trace driver, and the probe that looks
//! for a pure loop is a *window* over that driver instead of `MAX_PERIOD` interpreted steps:
//!
//! | Step | Rule |
//! |---|---|
//! | arm | take `S0` = the CPU at the end of a slice, `bus.probing = true`, `bus.impure = false`, `watch = { armed, pc: S0.pc }` |
//! | run | `run_fast` until the driver reports a dispatch at `watch.pc` after at least one instruction (a loop trace leaves through `LOOP_BACK` after every lap while the watch is armed), or `MAX_PERIOD` instructions have run |
//! | compare | at every report, and only when `bus.impure` is still clear: `same_state(cpu, S0)`; equal means a period `L = insns - S0.insns` |
//! | disarm | on a period, on `impure`, on a hook page, a `stop_pc` or a fault, or at the limit; the probe flags are restored on every path |
//! | skip | `k = (end - insns) / L`, `insns += k * L`, exactly the rule of `machine/idle.rs` |
//!
//! # Why a missed or a longer period costs speed only
//!
//! Every instruction of a window is real execution, so wherever it ends the machine is in the
//! state the interpreter reaches there. A skip is taken only when `same_state` holds between two
//! instants `L` instructions apart with nothing impure in between (the probe flags watch every
//! load and store through the same `SysBus` accessors as stage 1): from then on the loop is
//! periodic with period `L` (a multiple of the minimal period when the watch point is visited
//! every second lap), so `k * L` more instructions end in the same state as running them, and the
//! `(end - insns) % L` that remain run for real. The instants compared are a subset of the ones
//! the interpreter compares; a loop whose head is never a dispatch point is not skipped, and
//! stage 1's slice doubling bounds what a miss costs.
//!
//! [`Counted`](super::loopshape::Counted) loops do not open a window: their counter changes every
//! lap, so a state recurs inside `MAX_PERIOD` only when the step is large (the counter wraps
//! after a few laps, e.g. `add r0,r0,#0x40000000 ; cmp ; bne` has period 4). That case is a
//! missed skip, which costs speed only: no window opens and the result stays exact. When the
//! trace at the current pc has that shape the window is not opened (`WatchCounters::counted`).
//! Poll loops are windows like any other (`WatchCounters::poll`).
//!
//! Without the tier (`cfg.enabled == false`) the tick is stage 1 (`idle.rs`).
//!
//! # The tail of a tick
//!
//! After `Stop::Budget` the low memory is zeroed and the timer interrupt injected, as in
//! `Machine::run_tick_idle`. Both run through the plain `Machine::run`, whose `drop_stale_code`
//! pops pages the tier state never hears of (the seam forwards them; before it, this function is
//! the only caller), so every page a live trace reads is revalidated afterwards ([`revalidate`]).
//!
//! # Mutation sites (L5, ids `647..=649`)
//!
//! [`MUTANTS`] lists them; `loopwatch/tests.rs` kills each by the tick comparison.

use super::idle::{run_idle_skip_v2, wake_at_end, MAX_SLICE_V2};
use super::loopshape::LoopShape;
use super::run::{run_fast, run_sb_full};
use super::{SbState, Watch};
use crate::cpu::{Cpu, Fault};
use crate::machine::boot::TIMER_IRQ;
use crate::machine::idle::{same_state, IdleStats, MAX_PERIOD, MIN_SLICE};
use crate::machine::{Machine, Stop, LOW_MEMORY, SENTINEL};
use crate::mem::HOOK_X;

#[cfg(test)]
pub(super) mod tests;

/// `(id, name)` of the mutation sites of this file (block `640..=649`, see `loopshape.rs`).
#[cfg(test)]
pub(crate) const MUTANTS: &[(u32, &str)] = &[
    (
        647,
        "loopwatch: a skip is taken without comparing the state",
    ),
    (648, "loopwatch: impurity does not end the window"),
    (649, "loopwatch: one period too many is skipped"),
];

#[cfg(test)]
#[inline(always)]
fn mutant(id: u32) -> bool {
    super::mutants::is_active(id)
}

#[cfg(not(test))]
#[inline(always)]
const fn mutant(_id: u32) -> bool {
    false
}

/// Deterministic counters of stage 2 (no wall clock).
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchCounters {
    /// Windows opened.
    pub windows: u64,
    /// Windows not opened because the trace at the pc is a counted loop.
    pub counted: u64,
    /// Windows opened at the head of a poll loop.
    pub poll: u64,
    /// Reports at the watch point.
    pub hits: u64,
    /// `same_state` calls.
    pub compares: u64,
    /// Windows that ended on impurity.
    pub impure: u64,
}

/// The tick of `Machine::run_tick_idle` with idle skipping v2: `insns` of virtual time, then (on
/// `Stop::Budget`) zero the low memory and inject the timer interrupt.
pub fn run_tick_idle_v2(
    m: &mut Machine,
    sb: &mut SbState,
    insns: u64,
    stats: &mut IdleStats,
) -> Stop {
    run_tick_idle_v2_counted(m, sb, insns, stats, &mut WatchCounters::default())
}

/// [`run_tick_idle_v2`] that adds the watch work to `c`.
pub fn run_tick_idle_v2_counted(
    m: &mut Machine,
    sb: &mut SbState,
    insns: u64,
    stats: &mut IdleStats,
    c: &mut WatchCounters,
) -> Stop {
    let stop = if sb.cfg.enabled {
        run_idle_watch(m, sb, insns, stats, c)
    } else {
        run_idle_skip_v2(m, insns, stats)
    };
    if matches!(stop, Stop::Budget) {
        m.bus.mem.zero(0, LOW_MEMORY as usize);
        m.inject_irq(TIMER_IRQ);
        revalidate(m, sb);
    }
    stop
}

/// Revalidate every page a live trace reads (module docs, "The tail of a tick").
fn revalidate(m: &mut Machine, sb: &mut SbState) {
    let mut pages: Vec<u32> = sb
        .cache
        .iter_live()
        .flat_map(|(_, t)| t.pages[..t.n_pages as usize].to_vec())
        .collect();
    pages.sort_unstable();
    pages.dedup();
    for p in pages {
        sb.on_stale(p, &mut m.bus.mem);
    }
}

/// `Machine::run_idle_skip` through the trace driver and the window of this file.
fn run_idle_watch(
    m: &mut Machine,
    sb: &mut SbState,
    budget: u64,
    stats: &mut IdleStats,
    c: &mut WatchCounters,
) -> Stop {
    let end = m.cpu.insns + budget;
    let mut slice = MIN_SLICE;
    while m.cpu.insns < end {
        let before = m.cpu.insns;
        let (_, stop) = run_sb_full(m, sb, slice.min(end - before), SENTINEL, m.stop_pc);
        stats.executed += m.cpu.insns - before;
        match stop {
            Stop::Budget => {}
            Stop::Fault(Fault::Wfi) => return wake_at_end(m, end, stats),
            other => return other,
        }
        if m.cpu.insns >= end {
            break;
        }
        if !worth_a_window(m, sb, c) {
            slice = (slice * 2).min(MAX_SLICE_V2);
            continue;
        }
        stats.probes += 1;
        let before = m.cpu.insns;
        let (period, stop) = window(m, sb, end - before, c);
        let ran = m.cpu.insns - before;
        stats.executed += ran;
        stats.probe_executed += ran;
        match stop {
            Some(Stop::Fault(Fault::Wfi)) => return wake_at_end(m, end, stats),
            Some(s) => return s,
            None => {}
        }
        match period {
            Some(l) => {
                let k = (end - m.cpu.insns) / l + u64::from(mutant(649));
                m.cpu.insns += k * l;
                stats.skips += 1;
                stats.skipped += k * l;
                slice = MIN_SLICE;
            }
            None => slice = (slice * 2).min(MAX_SLICE_V2),
        }
    }
    Stop::Budget
}

/// False when the trace at the pc is a counted loop (no state recurs there); counts poll heads.
fn worth_a_window(m: &Machine, sb: &SbState, c: &mut WatchCounters) -> bool {
    let Some(id) = sb
        .cache
        .lookup(m.cpu.r[15])
        .filter(|id| sb.cache.is_live(*id))
    else {
        return true;
    };
    match sb.cache.get(id).shape {
        LoopShape::Counted(_) => {
            c.counted += 1;
            false
        }
        LoopShape::Poll => {
            c.poll += 1;
            true
        }
        LoopShape::Other => true,
    }
}

/// Open a window of at most `MAX_PERIOD` instructions (contract of `Machine::probe_idle`): the
/// loop period when the CPU is back in the starting state with nothing impure in between, else
/// `None` (the instructions run are real progress) plus an optional stop. Restores the probe
/// flags and the watch on every path.
fn window(
    m: &mut Machine,
    sb: &mut SbState,
    limit: u64,
    c: &mut WatchCounters,
) -> (Option<u64>, Option<Stop>) {
    let start = m.cpu.clone();
    c.windows += 1;
    m.bus.probing = true;
    m.bus.impure = false;
    sb.watch = Watch {
        armed: true,
        hit: false,
        pc: start.r[15],
    };
    let out = window_loop(m, sb, &start, start.insns + limit.min(MAX_PERIOD), c);
    sb.watch = Watch::default();
    m.bus.probing = false;
    out
}

fn window_loop(
    m: &mut Machine,
    sb: &mut SbState,
    start: &Cpu,
    until_insns: u64,
    c: &mut WatchCounters,
) -> (Option<u64>, Option<Stop>) {
    let stop_pc = m.stop_pc;
    while m.cpu.insns < until_insns {
        let pc = m.cpu.r[15];
        if Some(pc) == stop_pc {
            return (None, Some(Stop::StopPc));
        }
        if m.bus.mem.flags(pc) & HOOK_X != 0 {
            return (None, None);
        }
        let fault = if m.predecode && !m.cpu.thumb && pc & 3 == 0 {
            run_fast(m, sb, until_insns, SENTINEL, stop_pc.unwrap_or(u32::MAX))
        } else {
            m.bus.pc = pc;
            m.cpu.step(&mut m.bus).err()
        };
        if let Some(f) = fault {
            return (None, Some(Stop::Fault(f)));
        }
        if m.bus.impure && !mutant(648) {
            c.impure += 1;
            return (None, None);
        }
        // any instant at the starting pc may be compared (the state test is the whole rule): the
        // dispatch point of the watch, the end of the budget, or a plain step
        sb.watch.hit = false;
        if m.cpu.r[15] == start.r[15] {
            c.hits += 1;
            c.compares += 1;
            if mutant(647) || same_state(&m.cpu, start) {
                return (Some(m.cpu.insns - start.insns), None);
            }
        }
    }
    (None, None)
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_counters_start_at_zero_and_the_flags_are_restored_by_a_window() {
        let mut m = Machine::new();
        m.cpu.r[15] = 0xC000_0000;
        m.bus.mem.write32(0xC000_0000, 0xEAFF_FFFE); // b .
        let mut sb = SbState {
            cfg: super::super::SbConfig::on(),
            ..SbState::default()
        };
        let mut c = WatchCounters::default();
        assert_eq!(c, WatchCounters::default());
        let (period, stop) = window(&mut m, &mut sb, 100, &mut c);
        assert_eq!(
            (period, stop),
            (Some(1), None),
            "b . is a loop of one instruction"
        );
        assert!(!m.bus.probing && !sb.watch.armed && !sb.watch.hit);
        assert_eq!((c.windows, c.hits, c.compares), (1, 1, 1));
    }
}
