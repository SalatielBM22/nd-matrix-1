//! Per-tick counters of the ARM0 instruction census (`arm-tick-census`, audit row A01): how many
//! guest instructions the firmware really executes in one 24 kHz tick, and when its DSP messages
//! appear. Pure functions on counters, no clock is read anywhere, so the report of one image and one
//! budget is the same on every host.

use crate::arm_bench::plan;
use nord_arm::machine::grouper::Message;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::metrics::digest_messages;
use nord_arm::machine::{Machine, Stop};
use nord_lle::digest_parts::{mix, nearest_rank, FNV};
use nord_lle::tick_budget::HARDWARE_TICK_INSNS;

/// What one engine tick did, from the idle-skipping counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickRec {
    /// Guest instructions executed inside the budget (probes included, see `IdleStats`).
    pub executed: u64,
    /// Instructions of the budget that idle skipping advanced without executing.
    pub skipped: u64,
    /// Instructions of the timer interrupt handler, run after the budget.
    pub isr: u64,
    /// DSP messages completed in this tick.
    pub msgs: u32,
}

impl TickRec {
    /// Instructions the firmware needed in this tick: everything it executed, the spin it skipped
    /// excluded.
    pub fn need(&self) -> u64 {
        self.executed + self.isr
    }

    /// True when the whole budget went to real work (nothing was skipped): the firmware wanted
    /// more than the budget, so `need` is a lower bound for this tick.
    pub fn bound(&self) -> bool {
        self.skipped == 0
    }
}

/// Summary of one phase at one budget.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhaseStats {
    pub name: String,
    pub ticks: u64,
    /// Sum of `need` over the phase.
    pub need_total: u64,
    pub need_p50: u64,
    pub need_p90: u64,
    pub need_p99: u64,
    pub need_max: u64,
    /// Ticks that used the whole budget (`TickRec::bound`).
    pub bound: u64,
    /// Ticks whose `need` exceeds the hardware ceiling [`HARDWARE_TICK_INSNS`].
    pub over_ceiling: u64,
    pub msgs: u64,
    /// Median and maximum instructions of the interrupt handlers per tick.
    pub isr_p50: u64,
    pub isr_max: u64,
    /// Phase-relative tick of the first message and of the 10th, 50th and 90th percentile and the
    /// last one (`None` without messages).
    pub msg_ticks: Option<[u64; 5]>,
}

/// Summarises the ticks of one phase.
pub fn summarise(name: &str, recs: &[TickRec]) -> PhaseStats {
    let mut need: Vec<u64> = recs.iter().map(TickRec::need).collect();
    need.sort_unstable();
    let mut isr: Vec<u64> = recs.iter().map(|r| r.isr).collect();
    isr.sort_unstable();
    // every message's phase-relative tick, in order
    let mut at: Vec<u64> = Vec::new();
    for (t, r) in recs.iter().enumerate() {
        at.extend(std::iter::repeat_n(t as u64, r.msgs as usize));
    }
    PhaseStats {
        name: name.to_string(),
        ticks: recs.len() as u64,
        need_total: need.iter().sum(),
        need_p50: nearest_rank(&need, 500),
        need_p90: nearest_rank(&need, 900),
        need_p99: nearest_rank(&need, 990),
        need_max: need.last().copied().unwrap_or(0),
        bound: recs.iter().filter(|r| r.bound()).count() as u64,
        over_ceiling: need.iter().filter(|n| **n > HARDWARE_TICK_INSNS).count() as u64,
        msgs: at.len() as u64,
        isr_p50: nearest_rank(&isr, 500),
        isr_max: isr.last().copied().unwrap_or(0),
        msg_ticks: (!at.is_empty()).then(|| {
            [
                at[0],
                nearest_rank(&at, 100),
                nearest_rank(&at, 500),
                nearest_rank(&at, 900),
                at[at.len() - 1],
            ]
        }),
    }
}

/// FNV-1a digest of every message together with the global tick it was drained at: two runs agree
/// only when the same messages arrive in the same ticks (`digest_messages` ignores the tick).
pub fn timed_digest(timed: &[(u64, Message)]) -> u64 {
    let mut h = FNV;
    for (t, m) in timed {
        for w in [
            *t,
            m.path as u64,
            m.comm as u64,
            m.word1 as u64,
            m.word2 as u64,
            m.pc as u64,
        ] {
            mix(&mut h, w);
        }
    }
    h
}

/// One phase of a run: the benchmark phase name and its ticks.
pub struct PhaseRun {
    pub name: &'static str,
    pub recs: Vec<TickRec>,
}

/// All phases of [`plan`] at one budget.
pub struct BudgetRun {
    pub budget: u64,
    pub phases: Vec<PhaseRun>,
    /// Every message with the global tick it was drained at.
    pub timed: Vec<(u64, Message)>,
    /// `digest_messages` of the messages in order (tick-blind).
    pub digest: u64,
    /// Digest of the same messages sorted by content: equal when only the order or the tick of
    /// arrival differs, not the messages.
    pub set_digest: u64,
    /// `Machine::state_hash` at the end.
    pub state: u64,
}

/// Runs the phases of `arm_bench::plan(scale)` on a clone of `base`, `budget` instructions per
/// tick, and records the counters of every tick. No clock is read.
pub fn run_budget(base: &Machine, budget: u64, scale: usize) -> Result<BudgetRun, String> {
    let mut m = base.clone();
    m.bus.trace = None;
    let (mut idle, mut buf) = (IdleStats::default(), Vec::with_capacity(4096));
    let (mut phases, mut timed, mut all) = (Vec::new(), Vec::new(), Vec::new());
    let mut global = 0u64;
    for (name, ticks, action) in plan(scale) {
        let mut recs = Vec::with_capacity(ticks);
        for i in 0..ticks {
            buf.clear();
            let (c0, e0, s0) = (m.cpu.insns, idle.executed, idle.skipped);
            if i == 0 {
                action(&mut m);
            }
            let stop = m.run_tick_idle(budget, &mut idle);
            if !matches!(stop, Stop::Budget) {
                return Err(format!("{name} tick {i}: ARM0 stopped with {stop:?}"));
            }
            m.drain_messages_into(&mut buf);
            let (executed, skipped) = (idle.executed - e0, idle.skipped - s0);
            recs.push(TickRec {
                executed,
                skipped,
                // everything after the budget: the timer handler and, on a key tick, the UART one
                isr: (m.cpu.insns - c0).saturating_sub(budget),
                msgs: buf.len() as u32,
            });
            timed.extend(buf.iter().map(|x| (global, *x)));
            all.extend_from_slice(&buf);
            global += 1;
        }
        phases.push(PhaseRun { name, recs });
    }
    Ok(BudgetRun {
        budget,
        phases,
        timed,
        digest: digest_messages(&all),
        set_digest: {
            all.sort_by_key(|x| (x.comm, x.path, x.word1, x.word2, x.pc));
            digest_messages(&all)
        },
        state: m.state_hash(),
    })
}

/// The per-tick section of the `arm-tick-census run` report: for every budget the phase table and
/// the digests, then which budgets give the same messages, the same order and the same arrival
/// ticks as the first one.
pub fn budget_report(base: &Machine, budgets: &[u64], scale: usize) -> Result<String, String> {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "\n== instructions the firmware needs per tick ==");
    let _ = writeln!(
        out,
        "need = executed + interrupt handlers per tick, skipped spin excluded; bound = ticks that used the whole budget; >ceil = ticks above 19,000"
    );
    let mut digests = Vec::new();
    for &b in budgets {
        let r = run_budget(base, b, scale)?;
        let _ = writeln!(out, "\n-- budget {b} instructions per tick --\n{HEADER}");
        for p in &r.phases {
            let _ = writeln!(out, "{}", row(&summarise(p.name, &p.recs)));
        }
        let td = timed_digest(&r.timed);
        let _ = writeln!(
            out,
            "messages {} digest {:016x} set digest {:016x} timed digest {td:016x} state {:016x}",
            r.timed.len(),
            r.digest,
            r.set_digest,
            r.state
        );
        digests.push((b, r.digest, r.set_digest, td));
    }
    let _ = writeln!(out, "\n== does the budget change the message stream? ==");
    let first = digests.first().copied();
    for (b, d, sd, td) in &digests {
        let _ = writeln!(
            out,
            "budget {b:>7} against {}: same message set {}, same order {}, same arrival ticks {}",
            first.map_or(0, |f| f.0),
            first.is_some_and(|f| f.2 == *sd),
            first.is_some_and(|f| f.1 == *d),
            first.is_some_and(|f| f.3 == *td)
        );
    }
    Ok(out)
}

/// One table row of a phase (the header is [`HEADER`]).
pub fn row(p: &PhaseStats) -> String {
    let mt = p.msg_ticks.map_or("-".to_string(), |[a, b, c, d, e]| {
        format!("{a}/{b}/{c}/{d}/{e}")
    });
    format!(
        "{:<9}{:>6}{:>12}{:>8}{:>8}{:>8}{:>8}{:>7}{:>7}{:>7}{:>7}{:>8}  {}",
        p.name,
        p.ticks,
        p.need_total,
        p.need_p50,
        p.need_p90,
        p.need_p99,
        p.need_max,
        p.bound,
        p.over_ceiling,
        p.isr_p50,
        p.isr_max,
        p.msgs,
        mt
    )
}

/// Column header of [`row`].
pub const HEADER: &str = "phase     ticks  need total     p50     p90     p99     max  bound  >ceil isr p50 isr max    msgs  msg tick first/p10/p50/p90/last";

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(executed: u64, skipped: u64, isr: u64, msgs: u32) -> TickRec {
        TickRec {
            executed,
            skipped,
            isr,
            msgs,
        }
    }

    fn msg(w: u32) -> Message {
        Message {
            path: 1,
            comm: 2,
            word1: w,
            word2: 0,
            pc: 3,
            age: 0,
        }
    }

    #[test]
    fn need_counts_the_executed_and_the_interrupt_but_not_the_skipped_spin() {
        let r = rec(3_000, 197_000, 400, 0);
        assert_eq!(r.need(), 3_400);
        assert!(!r.bound());
        assert!(rec(200_000, 0, 400, 0).bound());
    }

    #[test]
    fn a_phase_summary_counts_bound_ticks_the_ceiling_and_message_ticks() {
        let recs = [
            rec(3_000, 197_000, 400, 0),
            rec(200_000, 0, 400, 2),
            rec(200_000, 0, 400, 1),
            rec(3_000, 197_000, 400, 1),
        ];
        let p = summarise("load", &recs);
        assert_eq!((p.ticks, p.bound, p.over_ceiling, p.msgs), (4, 2, 2, 4));
        assert_eq!(p.need_total, 2 * 3_400 + 2 * 200_400);
        assert_eq!((p.need_p50, p.need_max), (3_400, 200_400));
        // messages at ticks 1, 1, 2, 3
        assert_eq!(p.msg_ticks, Some([1, 1, 1, 3, 3]));
        assert_eq!((p.isr_p50, p.isr_max), (400, 400));
        assert_eq!(summarise("idle", &[rec(1, 1, 1, 0)]).msg_ticks, None);
    }

    #[test]
    fn the_timed_digest_sees_the_tick_a_message_arrives_in() {
        let a = [(1, msg(5)), (2, msg(6))];
        let b = [(1, msg(5)), (3, msg(6))];
        assert_eq!(timed_digest(&a), timed_digest(&a));
        assert_ne!(timed_digest(&a), timed_digest(&b));
        assert_ne!(timed_digest(&a), timed_digest(&[]));
    }

    /// ARM0 spinning on `b .` (every tick is skipped) or on `add r0,r0,#1; b .-4` (never skipped).
    fn machine(busy: bool) -> Machine {
        let mut m = Machine::new();
        let code: &[u32] = if busy {
            &[0xE280_0001, 0xEAFF_FFFD]
        } else {
            &[0xEAFF_FFFE]
        };
        for (i, w) in code.iter().enumerate() {
            m.bus.mem.write32(0xC000_0000 + 4 * i as u32, *w);
        }
        m.cpu.r[15] = 0xC000_0000;
        m
    }

    #[test]
    fn an_idle_machine_needs_almost_nothing_and_a_busy_one_uses_every_budget() {
        let idle = run_budget(&machine(false), 20_000, 1).unwrap();
        let names: Vec<_> = idle.phases.iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            ["load", "idle", "key1 on", "key1 off", "key8 on", "key8 off"]
        );
        for p in &idle.phases {
            let s = summarise(p.name, &p.recs);
            assert_eq!((s.bound, s.over_ceiling, s.msgs), (0, 0, 0), "{}", p.name);
            assert!(s.need_max < 500, "{}: {s:?}", p.name);
        }
        let busy = run_budget(&machine(true), 20_000, 1).unwrap();
        for p in &busy.phases {
            let s = summarise(p.name, &p.recs);
            assert_eq!(s.bound, s.ticks, "{}", p.name);
            assert_eq!(s.need_p50, 20_000);
            assert_eq!(
                s.over_ceiling, s.ticks,
                "20,000 is above the 19,000 ceiling"
            );
        }
    }

    #[test]
    fn two_runs_of_one_budget_agree_and_the_state_follows_the_budget() {
        let m = machine(true);
        let (a, b) = (
            run_budget(&m, 1_000, 1).unwrap(),
            run_budget(&m, 1_000, 1).unwrap(),
        );
        assert_eq!(
            (a.state, a.digest, a.timed.len()),
            (b.state, b.digest, b.timed.len())
        );
        assert_ne!(a.state, run_budget(&m, 2_000, 1).unwrap().state);
    }

    #[test]
    fn the_budget_report_has_a_table_per_budget_and_compares_with_the_first() {
        let r = budget_report(&machine(true), &[1_000, 2_000], 1).unwrap();
        assert!(r.contains("-- budget 1000 instructions per tick --"), "{r}");
        assert!(r.contains("-- budget 2000 instructions per tick --"), "{r}");
        assert_eq!(r.matches(HEADER).count(), 2);
        assert!(
            r.contains("budget    1000 against 1000: same message set true"),
            "{r}"
        );
        // a spinning machine sends nothing, so the message streams are equal; the state is not
        assert!(
            r.contains("budget    2000 against 1000: same message set true"),
            "{r}"
        );
        assert!(budget_report(&machine(false), &[], 1)
            .unwrap()
            .contains("== does the budget"));
    }

    #[test]
    fn rows_have_the_columns_of_the_header() {
        let p = summarise("idle", &[rec(1, 9, 1, 0)]);
        assert!(row(&p).starts_with("idle "));
        assert!(row(&p).ends_with("  -"));
        assert!(HEADER.starts_with("phase"));
    }
}
