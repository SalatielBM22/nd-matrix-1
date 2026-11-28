//! Deterministic counters of the native tier on synthetic workloads (test build only).
//!
//! OWNER: W4-NCORE. No wall-clock anywhere: a workload runs a fixed number of steps per pass on a
//! fixed state, and the report is made of counts. [`bench_run`] is the entry the measurements use:
//!
//! ```text
//! NORD_NATIVE_BENCH=alu_move:native:200 cargo test --release -p nord-sharc --features uop-native \
//!     --lib native::bench::bench_run -- --exact --nocapture
//! ```
//!
//! prints one `native-bench` line (workload, mode, passes, the dispatch counters), and run under
//! `valgrind --tool=callgrind` the host instruction count of the whole process, from which the
//! per-pass figure is the difference of two runs with different pass counts divided by the
//! difference (`tools/` is not involved; the numbers in the PR come from that command). Without
//! the variable the test returns at once: it measures, it does not assert.
//!
//! Workloads are synthetic (no firmware): programs drawn from the instruction kinds the inline
//! families take, in a ratio chosen to resemble the move-heavy audio code of the design's cost
//! model (ASSUMED: 2 moves per ALU op, a jump back at the end), on a state with data indices in
//! the SRAM window, linear buffers and no watch (`flow`: conditional jumps over fixed ALU
//! instructions, short blocks). They show what the inline families change in the
//! dispatch counts and in host instructions; they say nothing about the ORG Core2 pass, which
//! needs the firmware image and is not available to this change.
use super::cache::NativeStats;
use super::sieve::pool;
use super::{FAM_FIXED, FAM_FLOW, FAM_MOVE};
use crate::core::uop::config::{UopConfig, UopStats};
use crate::core::uop::exec::h_fixed::kinds::ALU_OPS;
use crate::core::uop::exec::h_flow::enc;
use crate::core::uop::types::{KindFamily, UopKind};
use crate::core::uop::verify::gen::{
    core_with_code, fill_state, random_program_from, Rng, CODE_PC,
};
use crate::core::Core;

/// How a workload runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// `Core::run`.
    Interp,
    /// Tier 1.
    Tier1,
    /// Native, every uop a call of its handler.
    CallThreaded,
    /// Native with the inline families (fixed ALU, moves, flow).
    Inline,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "interp" => Mode::Interp,
            "tier1" => Mode::Tier1,
            "native0" => Mode::CallThreaded,
            "native" => Mode::Inline,
            _ => return None,
        })
    }
}

/// Steps per pass.
pub(crate) const PASS_STEPS: u64 = 1000;

/// A workload program: instruction count and parcels.
pub(crate) fn program(name: &str) -> Option<Vec<u16>> {
    let mut rng = Rng::new(0xBE_9C4);
    let moves = pool(|k| {
        UopKind(k).family() == Some(KindFamily::Move)
            && k != UopKind::MOVE_BASE + 0x2A
            && k != UopKind::MOVE_BASE + 0x24
    });
    let mut p = Vec::new();
    match name {
        // two moves for each ALU op, ALU ops always TRUE and mostly add, subtract and logic
        "alu_move" => {
            for k in 0..30 {
                if k % 3 == 2 {
                    let op = [0x01, 0x02, 0x40, 0x41, 0x42, 0x21][rng.below(6) as usize];
                    p.extend(alu_true(&mut rng, op));
                } else {
                    p.extend(random_program_from(&mut rng, &moves, 1));
                }
            }
        }
        // conditional jumps over fixed ALU instructions (a NOP is an `Interp` uop, which would
        // make this a measurement of the interpreter): blocks of 3 to 5 steps, two thirds of the
        // jumps taken
        "flow" => {
            for k in 0..20u32 {
                let at = CODE_PC + p.len() as u32;
                let cond = [31, 0, 3, 16, 19, 1][rng.below(6) as usize];
                p.extend(enc::jump(cond, at + 3 + 3 * (k % 3), false, false));
                for _ in 0..(k % 3) + 2 {
                    p.extend(alu_true(&mut rng, 0x01));
                }
            }
        }
        _ => return None,
    }
    p.extend(enc::jump(31, CODE_PC, false, false));
    Some(p)
}

/// `Rn = Rx op Ry` under `IF TRUE`, the destination one of R8..R15 and the operands one of
/// R0..R7. The operands are never written by an ALU op (loads write small data values), so the
/// results stay small: no overflow, no sticky bail, the same work every pass.
fn alu_true(rng: &mut Rng, op: u8) -> Vec<u16> {
    assert!(ALU_OPS.contains(&op));
    let c = crate::core::uop::exec::h_fixed::kinds::word(
        op,
        8 + rng.below(8) as u8,
        rng.below(8) as u8,
        rng.below(8) as u8,
    );
    vec![0x0100 | 31 << 1, (c >> 16) as u16, c as u16]
}

/// A start state in which nothing bails: small operands (no overflow, no arithmetic exception),
/// linear buffers, data indices in the SRAM window at small values, no watch, no interrupt.
pub(crate) fn steady_state(c: &mut Core, simd: bool) {
    fill_state(c, &mut Rng::new(7), simd);
    for k in 0..16 {
        (c.r[k], c.s[k]) = (k as u32 + 1, 2 * k as u32 + 3);
        (c.i[k], c.m[k], c.l[k], c.b[k]) = (0x9_2000 + 16 * k as u32, 1, 0, 0);
    }
    for a in 0x9_2000..0x9_2400 {
        let _ = c.dm_write(a, a % 7 + 1);
    }
    c.mode1 &= crate::core::MODE1_PEYEN;
    c.sys.astat_extra = [0; 2];
    (c.flags, c.flags_y) = (Default::default(), Default::default());
    (c.watch_len, c.rwatch_on, c.imask) = (0, false, 0);
    c.irq.due = u64::MAX;
}

/// What a run reports.
#[derive(Debug)]
pub(crate) struct Counters {
    pub native: NativeStats,
    pub tier1: UopStats,
    pub steps: u64,
}

/// Runs `passes` passes of workload `name` in `mode` on PEy `simd`.
pub(crate) fn run(name: &str, mode: Mode, passes: u64, simd: bool) -> Option<Counters> {
    let p = program(name)?;
    let mut c = core_with_code(&p);
    steady_state(&mut c, simd);
    let range = [(CODE_PC, CODE_PC + p.len() as u32)];
    let families = FAM_FIXED | FAM_MOVE | FAM_FLOW;
    match mode {
        Mode::Interp => {}
        Mode::Tier1 => {
            c.enable_uop(UopConfig::default(), &range).ok()?;
        }
        Mode::CallThreaded | Mode::Inline => {
            let cfg = UopConfig {
                native: true,
                families: if mode == Mode::Inline { families } else { 0 },
                ..UopConfig::default()
            };
            c.enable_uop_native(cfg, &range).ok()?;
        }
    }
    for _ in 0..passes {
        if mode == Mode::Interp {
            c.run(PASS_STEPS);
        } else {
            c.run_uop(PASS_STEPS);
        }
    }
    Some(Counters {
        native: c.uop_native_stats(),
        tier1: c.uop_stats(),
        steps: c.steps,
    })
}

#[test]
fn bench_run() {
    let Ok(spec) = std::env::var("NORD_NATIVE_BENCH") else {
        return;
    };
    let f: Vec<&str> = spec.split(':').collect();
    let (name, mode, passes) = (
        f[0],
        Mode::parse(f[1]).expect("mode: interp, tier1, native0, native"),
        f[2].parse::<u64>().expect("passes"),
    );
    let simd = f.get(3).is_none_or(|s| *s != "nosimd");
    let r = run(name, mode, passes, simd).expect("workload");
    let t = r.tier1;
    eprintln!(
        "native-bench workload={name} mode={mode:?} simd={simd} passes={passes} steps={} \
         tier1[blocks={} uops={} steps_uop={} interp_steps={} core_steps={} exits={:?} guard_fail={:?}] native[{:?}]",
        r.steps, t.blocks_run, t.uops, t.steps_uop, t.steps_interp_uop, t.steps_core_step, t.exits, t.guard_fail, r.native
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workloads_exist_and_a_run_is_deterministic() {
        for w in ["alu_move", "flow"] {
            let a = run(w, Mode::Inline, 3, true).unwrap();
            let b = run(w, Mode::Inline, 3, true).unwrap();
            assert_eq!((a.native, a.steps), (b.native, b.steps), "{w}");
            assert_eq!(a.steps, 3 * PASS_STEPS);
        }
        assert!(program("nope").is_none());
    }

    /// The inline families replace handler calls: the same workload attempts the same uops, with
    /// fewer calls of Tier 1 handlers.
    #[test]
    fn the_inline_families_take_dispatches_off_the_handlers() {
        for w in ["alu_move", "flow"] {
            let base = run(w, Mode::CallThreaded, 5, true).unwrap().native;
            let inl = run(w, Mode::Inline, 5, true).unwrap().native;
            assert_eq!(base.attempted, inl.attempted, "{w}: same uops reached");
            assert_eq!(base.inline_uops, 0);
            assert!(inl.inline_uops > 0, "{w}: {inl:?}");
            assert!(
                inl.handler_calls < base.handler_calls,
                "{w}: {base:?} {inl:?}"
            );
            assert_eq!(inl.inline_uops + inl.handler_calls, inl.attempted);
        }
    }

    #[test]
    fn every_mode_ends_in_the_same_state() {
        use crate::core::uop::verify::compare::exact_diff;
        let p = program("alu_move").unwrap();
        let mk = |mode| {
            let mut c = core_with_code(&p);
            steady_state(&mut c, true);
            let r = [(CODE_PC, CODE_PC + p.len() as u32)];
            if mode {
                let cfg = UopConfig {
                    native: true,
                    families: FAM_FIXED | FAM_MOVE | FAM_FLOW,
                    ..UopConfig::default()
                };
                c.enable_uop_native(cfg, &r).unwrap();
                c.run_uop(4 * PASS_STEPS);
            } else {
                c.run(4 * PASS_STEPS);
            }
            c
        };
        assert_eq!(exact_diff(&mk(false), &mk(true)), None);
    }
}
