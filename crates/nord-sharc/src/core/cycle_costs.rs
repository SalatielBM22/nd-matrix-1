//! Opt-in extra cycle costs of taken branches and dual-bus accesses (bean `ns4-f8ya`).
//!
//! Off by default: the clock then counts one cycle per instruction (`timer.rs`) and every golden
//! digest stays as it is. With [`Core::cycle_costs`] set, the interpreter ([`Core::step`]) adds the
//! extra cycles below to `irq.stall` (so `EMUCLK`, `TCOUNT` and the interrupt clock see them) and
//! lowers `irq.due` by the same amount, which keeps interrupt deadlines on the same cycle. The JIT
//! and AOT tiers do not charge these costs: run the interpreter when the flag is set.
//!
//! Costs are cycles above the one cycle the model already counts. Warm = second pass of the same
//! code (instruction fetch and branch target buffer warm), the state in a running loop.
//!
//! | Class | ADSP-21489 | ADSP-21571 warm |
//! |---|---|---|
//! | taken `JUMP` | +3, +0 inside a hardware loop (delayed +1) | +2 (delayed +0) |
//! | `CALL` | +3 (delayed +1) | +6 (delayed +5) |
//! | `RTS` / `RTI` | +3 (delayed +1) | +9 (delayed +6) |
//! | `DM` + `PM` access in one instruction, same block | +1 | +1 |
//! | loop entry (`LCNTR`, `DO UNTIL`) | `LCNTR` 1 pass: +4 (body 1), +3 (body 2, 3); 2 or 3 passes: +4 (body 1); `DO UNTIL` +2 | `LCNTR` +11 if passes x body < 12, `DO UNTIL` +10 |
//!
//! VERIFIED (21489): `cycle_measured.txt` (`jump next`, `jump (db) 2 nop`, `call/rts`,
//! `call (db)/rts (db)`, `cat rti`, second pass `dm+pm dual read #2`) and in loops
//! `cost_steady_measured.txt` (`dual read` same block 2.0 cycles per iteration, in two blocks 1.0, `pm read` 1.0). VERIFIED
//! (21571 warm, simulator only, not silicon): `cycle21_measured.txt` `jump next #2`, `jump (db) 2
//! nop #2`, `call/rts #2`, `call (db)/rts (db) #2`, `dm+pm dual read #2`. ASSUMED: the split of the
//! 21571 `call` + `rts` pair into +6 / +9 (delayed +5 / +6); only their sums are measured (`call` +
//! `pop pcstk` = 6 bounds `call` at 6). Not
//! modelled (pinned in `cycle_measured.rs`): the cold-pass extras, a flag read after `COMP`, loop
//! set-up, mode and DAG latencies, IOP and L2 accesses.
use super::Core;

/// Address bits below the memory block of a data address. ASSUMED granularity: 64 K words
/// (`>> 16`). VERIFIED only at two points on the 21489 simulator (`cost_steady_measured.txt`,
/// `dual read` with both addresses at `0xb2011`: +1 per access; `dual read split`, `DM` at `0xb2011`
/// and `PM` at `0xc0000`: +0). A finer or coarser block size would move the boundary.
const BLOCK_SHIFT: u32 = 16;

impl Core {
    /// Adds `extra` cycles to the core clock and moves the interrupt deadline with it.
    #[inline]
    pub(super) fn charge(&mut self, extra: u64) {
        self.irq.stall += extra;
        self.irq.due = self.irq.due.saturating_sub(extra);
    }

    /// Extra cycles of a taken branch: `call` for `CALL`, `ret` for `RTS` / `RTI`.
    #[inline]
    pub(super) fn charge_branch(&mut self, call: bool, ret: bool, delayed: bool, target: u32) {
        if !self.cycle_costs {
            return;
        }
        let in_loop = self
            .loops
            .last()
            .is_some_and(|l| (l.start..=l.end).contains(&target));
        let extra = match (self.sharc_plus, call, ret, delayed) {
            // a plain jump to an address inside the running hardware loop is free on the 21489
            // (`cat jump inside loop`); one leaving it pays (`cat jump loop abort`)
            (false, false, false, false) if in_loop => 0,
            (false, _, _, false) => 3,
            (false, _, _, true) => 1,
            (true, false, false, false) => 2,
            (true, false, false, true) => 0,
            (true, true, _, false) => 6,
            (true, true, _, true) => 5,
            (true, _, true, false) => 9,
            (true, _, true, true) => 6,
        };
        self.charge(extra);
    }

    /// Extra cycles of entering a hardware loop (`LCNTR` with `count`, or `DO UNTIL` with `None`)
    /// whose body is `start..=end`.
    pub(super) fn charge_loop_entry(&mut self, count: Option<u32>, start: u32, end: u32) {
        if !self.cycle_costs {
            return;
        }
        let body = self.body_len(start, end) as u64;
        let extra = match (self.sharc_plus, count) {
            (false, None) => 2,
            (false, Some(n)) => lcntr_entry_21489(n, body),
            (true, None) => 10,
            (true, Some(n)) => 11 * u64::from(u64::from(n) * body < 12),
        };
        self.charge(extra);
    }

    /// Extra cycle of an instruction whose `DM` and `PM` accesses fall into the same memory block
    /// (one block serves one access per cycle). Two blocks cost nothing extra.
    #[inline]
    pub(super) fn charge_dual_access(&mut self, dm_addr: u32, pm_addr: u32) {
        if self.cycle_costs && dm_addr >> BLOCK_SHIFT == pm_addr >> BLOCK_SHIFT {
            self.charge(1);
        }
    }
}

/// 21489 `LCNTR` entry cost by passes `n` and body instructions `body` (columns 1 to 6, rows `n` =
/// 1, 2 to 3, 4 and more). Only the cells of 3 or more of the probe table in
/// `docs/research/sharc-loops.md` are charged: its +1 cells are context dependent (they close `firf`
/// but overshoot `biquad` by 6 % on the libdsp routines, `cces-cycle-model-check.md`), so they stay 0.
/// ASSUMED: `n` = 5, 6, 7 follow the `n` = 4, 8 row; bodies longer than 6 follow column 6.
fn lcntr_entry_21489(n: u32, body: u64) -> u64 {
    const ROWS: [[u64; 6]; 3] = [[4, 3, 3, 0, 0, 0], [4, 0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 0]];
    let row = match n {
        0 | 1 => 0,
        2 | 3 => 1,
        _ => 2,
    };
    ROWS[row][(body.clamp(1, 6) - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::super::probe_fixture::{measured, Fixture};
    use super::super::support::core_at_zero;
    use super::super::Core;

    const FX: &str = include_str!("../../../../docs/research/sharc-seq/loopcost_loops_fixture.txt");
    const ME: &str =
        include_str!("../../../../docs/research/sharc-seq/loopcost_loops_measured.txt");
    const NA: &str = include_str!("../../../../docs/research/sharc-seq/loopcost_loops_names.json");
    const FX21: &str =
        include_str!("../../../../docs/research/sharc-seq/loopcost21_loops_fixture.txt");
    const ME21: &str =
        include_str!("../../../../docs/research/sharc-seq/loopcost21_loops_measured.txt");

    /// `(name, model cycles, simulator cold cycles)` of every `loops` case, costs on.
    fn costed(fx: &str, me: &str, plus: bool) -> Vec<(String, u32, u32)> {
        let mut c = Core::new(&[]);
        c.sharc_plus = plus;
        c.cycle_costs = true;
        let got = Fixture::parse(fx)
            .run(&mut c, 400_000)
            .expect("loops probe ran");
        let want = measured(me);
        let q: Vec<&str> = NA.split('"').skip(1).step_by(2).collect();
        let at = q.iter().position(|n| *n == "names").expect("names key");
        let names = &q[at + 1..];
        let n = names.len() / 2;
        (0..n)
            .map(|i| (names[i].to_string(), got[3 * i], want[3 * i]))
            .collect()
    }

    #[test]
    fn loop_entry_costs_close_the_21489_loops_rows_of_three_or_more_cycles() {
        let rows = costed(FX, ME, false);
        assert_eq!(rows.len(), 30 + 55);
        for (name, model, sim) in &rows {
            let one_cell = name.starts_with("lcntr N1 B")
                && matches!(name.as_bytes()[name.len() - 1], b'1'..=b'3')
                || name.starts_with("lcntr N2 B1")
                || name.starts_with("lcntr N3 B1")
                || name.starts_with("until");
            if one_cell {
                assert_eq!(model, sim, "{name}");
            }
        }
    }

    #[test]
    fn loop_entry_costs_close_every_21571_counter_loop_row() {
        let rows = costed(FX21, ME21, true);
        let lcntr: Vec<_> = rows.iter().filter(|r| r.0.starts_with("lcntr")).collect();
        assert_eq!(lcntr.len(), 30);
        for (name, model, sim) in lcntr {
            assert_eq!(model, sim, "{name}");
        }
    }

    /// `LCNTR = R0` loop over three instructions, once through (`R0` = 1): the 21489 table charges
    /// +3 at the entry. Every tier entry point must count the same cycles as the interpreter.
    fn once_through_core(costs: bool) -> super::super::Core {
        let mut program = vec![0x0d00u16, 0x0000, 3 + 3 + 3];
        program.extend_from_slice(&[0x013e, 0x0000, 0x1312].repeat(3));
        let mut c = core_at_zero(&program);
        c.r[0] = 1;
        c.cycle_costs = costs;
        c
    }

    #[test]
    fn every_tier_entry_counts_the_interpreter_cycles_when_the_costs_are_on() {
        let mut reference = once_through_core(true);
        assert_eq!(reference.run(4), None);
        assert_eq!(reference.cycles(), 4 + 3, "interpreter: +3 loop entry");
        let mut off = once_through_core(false);
        assert_eq!(off.run(4), None);
        assert_eq!(off.cycles(), 4);

        #[cfg(feature = "jit")]
        {
            let mut j = once_through_core(true);
            assert_eq!(j.run_jit(4), None);
            assert_eq!(j.cycles(), reference.cycles(), "run_jit");
            let mut jp = once_through_core(true);
            let mut prof = super::super::JitProfile::default();
            assert_eq!(jp.run_jit_profiled(4, &mut prof), None);
            assert_eq!(jp.cycles(), reference.cycles(), "run_jit_profiled");
            assert_eq!(prof.cache_misses_compiled, 0, "no block compiled");
        }
        let mut a = once_through_core(true);
        assert_eq!(a.run_aot(4), None);
        assert_eq!(a.cycles(), reference.cycles(), "run_aot");
        let mut u = once_through_core(true);
        assert_eq!(u.run_uop(4), None);
        assert_eq!(u.cycles(), reference.cycles(), "run_uop");
    }

    #[test]
    fn the_costs_are_off_by_default() {
        let c = core_at_zero(&[0x0001]);
        assert!(!c.cycle_costs);
    }

    #[test]
    fn a_charge_moves_the_interrupt_deadline_with_the_clock() {
        let mut c = core_at_zero(&[0x0001]);
        c.irq.due = 100;
        c.charge(7);
        assert_eq!((c.irq.stall, c.irq.due), (7, 93));
        c.irq.due = 3;
        c.charge(7);
        assert_eq!(c.irq.due, 0);
    }

    #[test]
    fn a_dual_access_costs_one_cycle_only_inside_one_block() {
        let mut c = core_at_zero(&[0x0001]);
        c.charge_dual_access(0xb2011, 0xb2020);
        assert_eq!(c.irq.stall, 0, "off by default");
        c.cycle_costs = true;
        c.charge_dual_access(0xb2011, 0xb2020);
        assert_eq!(c.irq.stall, 1);
        c.charge_dual_access(0xb2011, 0xc0000);
        assert_eq!(c.irq.stall, 1, "two blocks");
    }

    #[test]
    fn branch_charges_follow_the_class_table_and_only_when_enabled() {
        let mut c = core_at_zero(&[0x0001]);
        c.charge_branch(false, false, false, 0);
        assert_eq!(c.irq.stall, 0, "off by default");
        c.cycle_costs = true;
        for (plus, call, ret, delayed, want) in [
            (false, false, false, false, 3),
            (false, true, false, true, 1),
            (false, false, true, false, 3),
            (true, false, false, false, 2),
            (true, false, false, true, 0),
            (true, true, false, false, 6),
            (true, true, false, true, 5),
            (true, false, true, false, 9),
            (true, false, true, true, 6),
        ] {
            c.sharc_plus = plus;
            c.irq.stall = 0;
            c.charge_branch(call, ret, delayed, 0);
            assert_eq!(c.irq.stall, want, "{plus} {call} {ret} {delayed}");
        }
    }
}
