//! OWNER: W3-NINT. Native memory instructions against the interpreter on the testkit `LogBus`:
//! the registers, the flags, the fault, the memory and the ordered access log
//! `(kind, address, value, pc)` are compared, not only the final state.
//!
//! One case is one instruction word (any memory family of `testgen::words`) on a random state.
//! The oracle is `Cpu::step` on a `LogBus` with fill `f`. The native side is the real backend
//! (`NativeBackend::run`, so the exit protocol is part of the proof) on a `SysBus` whose guest
//! world (`lower_mem::harness::world_from`) holds exactly the bytes the `LogBus` serves, so
//! equal loads give equal values. Native code cannot log by itself: while a
//! `accesslog::Recorder` is alive the memory lowerers append one record after each fast-path
//! access, in emission order, which is the order native code performs the accesses.
//!
//! * The trace is the one `testgen::lower_single` makes, compiled by `NativeBackend::compile`.
//!   A trace the backend declines stays on tier 2 (`Skipped`).
//! * When native code completes the trace, the logs, the CPU and every word of the world must
//!   be equal (`Completed`). When it leaves for the interpreter (`EXIT_STEPPED`) the access
//!   went to a page the fast path does not take, so the log must be empty and, if the whole trace
//!   was lowered, the oracle's accesses must really include one the fast path refuses
//!   (`Stepped`): native code may not leave when it could have run.
//!
//! Mutants `894` (STM stores the highest register first) and `895` (STRD stores the high word
//! first) change only the order of two stores to different words, which leaves the final memory
//! equal: the log comparison is what kills them (`wrong_store_order_*`).

use super::accesslog::Recorder;
use super::backend::NativeBackend;
use super::codegen::{build_function_report, lower_uop};
use super::lower_mem::harness::{
    page_addr, random_state, world_from, CODE, HOOKED_R, HOOKED_W, HOOKED_X, PAGES, RAM0, RAM1,
    RAM2, UNMAPPED, UNMAPPED_HOOKED,
};
use crate::cpu::Cpu;
use crate::machine::sb::backend::{Backend, EXIT_STEPPED};
use crate::machine::sb::testgen::asm::{block, AL};
use crate::machine::sb::testgen::{lower_single, random_of, Family};
use crate::machine::sb::testkit::logbus::kind;
use crate::machine::sb::testkit::oracle::oracle_trace_on;
use crate::machine::sb::testkit::{CpuSnap, LogBus, Rng};
use crate::machine::sb::uop::Sb;
use crate::machine::SysBus;
use crate::mem::{HOOK_C, HOOK_R, HOOK_W};

/// Address of every instruction of the suite: inside the world's code page, so that the word is
/// part of the world (the interpreter's step on a `SysBus` fetches it) and no page outside the
/// world gets mapped, which would give the native side a zero page where the `LogBus` has data.
const PC: u32 = page_addr(CODE) + 0xF00;

/// Pages the world maps (with content): the words compared after a completed trace.
const MAPPED: [u32; 8] = [
    RAM0,
    RAM1,
    RAM2,
    HOOKED_R,
    HOOKED_W,
    CODE,
    HOOKED_X,
    PAGES + 1,
];

/// What one case did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Case {
    /// The backend kept the trace on tier 2.
    Skipped,
    /// Native code left for the interpreter.
    Stepped,
    /// Native code ran the whole trace; `loads` and `stores` are the oracle's counts.
    Completed { loads: usize, stores: usize },
}

/// Tally of a suite.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    pub cases: u64,
    pub skipped: u64,
    pub stepped: u64,
    pub completed: u64,
    pub loads: u64,
    pub stores: u64,
    /// Completed cases that made two or more accesses (`LDM`, `STM`, `LDRD`, `STRD`): the ones
    /// where the order is observable.
    pub multi: u64,
}

impl Tally {
    fn note(&mut self, c: Case) {
        self.cases += 1;
        match c {
            Case::Skipped => self.skipped += 1,
            Case::Stepped => self.stepped += 1,
            Case::Completed { loads, stores } => {
                self.completed += 1;
                self.loads += loads as u64;
                self.stores += stores as u64;
                self.multi += u64::from(loads + stores > 1);
            }
        }
    }
}

/// The loads the trace folded to constants are not performed natively: drop them from the
/// oracle's log (the same rule as `testgen::compare_outcome`'s caller).
fn without_folded_loads(bus: &mut LogBus, sb: &Sb) {
    let folded: Vec<u32> = sb.words.iter().skip(1).map(|w| w.0 & !3).collect();
    if !folded.is_empty() {
        bus.log
            .retain(|e| kind::is_store(e.0) || !folded.contains(&(e.1 & !3)));
    }
}

/// Whether the fast path refuses one of `log`'s accesses on the world `mem` (an unmapped page,
/// a hook flag, a transfer that leaves its first page): the independent statement of when
/// native code must leave.
fn refused(mem: &crate::mem::Mem, log: &[(u8, u32, u32, u32)]) -> bool {
    let first = log.first().map_or(0, |e| e.1 >> 12);
    log.iter().any(|&(k, a, _, _)| {
        let e = mem.entry(a);
        e & 0x0FFF_FFFF == 0
            || (!kind::is_store(k) && e & HOOK_R != 0)
            || (kind::is_store(k) && e & (HOOK_W | HOOK_C) != 0)
            || a >> 12 != first
    })
}

/// Run `word` on `cpu` through the interpreter on a `LogBus` and through the native backend on
/// the equal world; `Err` names the first difference.
pub(crate) fn case(
    be: &mut NativeBackend,
    rec: &Recorder,
    word: u32,
    cpu: &Cpu,
    fill: u32,
) -> Result<Case, String> {
    let mut cpu = cpu.clone();
    cpu.r[15] = PC;
    let cpu = &cpu;
    let mut oracle = LogBus::new(fill);
    oracle.poke32(PC, word);
    let probe = oracle.clone();
    let mut t = oracle_trace_on(cpu, oracle, 1);
    let sb = lower_single(word, PC, &|a| probe.peek32(a));
    without_folded_loads(&mut t.bus, &sb);

    rec.clear();
    let Some(id) = be.compile(&sb) else {
        return Ok(Case::Skipped);
    };
    let whole = build_function_report(&sb, be.call_conv(), be.ptr_type(), lower_uop)
        .is_some_and(|(_, r)| r.unsupported.is_none());
    let mut sys = SysBus::new();
    sys.mem = world_from(&mut |a| probe.peek32(a));
    // the interpreter's step maps an unmapped page: classify the accesses on the world as it was
    let before = sys.mem.clone();
    let mut got = cpu.clone();
    let mut left = 4u64;
    let out = be.run(id, &mut got, &mut sys, &mut left);
    be.release(id);
    let log = rec.as_bus();
    let what = |d: String| format!("word {word:#010x} fill {fill:#x}: {d}");

    if out.exit == EXIT_STEPPED {
        if !log.log.is_empty() {
            return Err(what(format!(
                "native code left for the interpreter after logging {:?}",
                log.log
            )));
        }
        if whole && !refused(&before, &t.bus.log) && t.fault.is_none() {
            return Err(what(format!(
                "native code left for the interpreter on a fast access: {:?}",
                t.bus.log
            )));
        }
        return Ok(Case::Stepped);
    }
    let fault = got.fault.take();
    if let Some(d) = CpuSnap::of(&t.cpu, t.fault).diff(&CpuSnap::of(&got, fault)) {
        return Err(what(format!("{d}; oracle log {:?}", t.bus.log)));
    }
    if let Some(d) = t.bus.diff(&log) {
        return Err(what(format!("access logs differ (oracle, native): {d}")));
    }
    if (sys.pc, left) != (t.bus.pc, 3) {
        return Err(what(format!(
            "bus.pc {:#x} vs {:#x}, left {left} vs 3",
            sys.pc, t.bus.pc
        )));
    }
    // the words the oracle stored to, always; the whole world on every 16th case, which finds a
    // store that landed anywhere else without reading 32 KiB per case
    let stored = t
        .bus
        .log
        .iter()
        .filter(|e| kind::is_store(e.0))
        .map(|e| e.1 & !3);
    let whole_world = MAPPED
        .iter()
        .flat_map(|p| (0..1024).map(move |w| page_addr(*p) + 4 * w));
    let words: Vec<u32> = if fill & 15 == 0 {
        whole_world.collect()
    } else {
        stored.collect()
    };
    for a in words {
        let (x, y) = (t.bus.peek32(a), sys.mem.read32(a));
        if x != y {
            return Err(what(format!(
                "memory [{a:#x}]: oracle {x:#x}, native {y:#x}"
            )));
        }
    }
    Ok(Case::Completed {
        loads: t.bus.loads(),
        stores: t.bus.stores(),
    })
}

/// The families the suite draws from.
pub(crate) const FAMILIES: [Family; 6] = [
    Family::Ldr,
    Family::Str,
    Family::Half,
    Family::Double,
    Family::Ldm,
    Family::Stm,
];

/// `n` random cases per family from `seed`.
pub(crate) fn suite(
    be: &mut NativeBackend,
    rec: &Recorder,
    seed: u64,
    n: u32,
    families: &[Family],
) -> Result<Tally, String> {
    let mut rng = Rng::new(seed);
    let mut tally = Tally::default();
    for family in families {
        for i in 0..n {
            let word = random_of(&mut rng, *family);
            let cpu = random_state(&mut rng, false);
            let fill = rng.next();
            let c = case(be, rec, word, &cpu, fill)
                .map_err(|e| format!("{family:?} case {i} (seed {seed:#x}): {e}"))?;
            tally.note(c);
        }
    }
    Ok(tally)
}

/// `stm r0, {r1, r2, r3}` and `strd r2, [r0]` on a RAM page: two or three stores to
/// different words, whose order only the log shows.
fn ordered_stores(be: &mut NativeBackend, rec: &Recorder) -> Result<(), String> {
    let mut rng = Rng::new(0x0DE5);
    for fill in 0..6 {
        let mut cpu = random_state(&mut rng, true);
        cpu.r[0] = page_addr(RAM1) + 0x40;
        (cpu.r[1], cpu.r[2], cpu.r[3]) = (0x1111_1111, 0x2222_2222, 0x3333_3333);
        let stm = block(AL, false, false, true, false, 0, 0b1110);
        let strd = 0xE1C0_20F0;
        for word in [stm, strd] {
            let c = case(be, rec, word, &cpu, fill)?;
            if !matches!(c, Case::Completed { stores, .. } if stores >= 2) {
                return Err(format!(
                    "word {word:#x} was not a native multi-store: {c:?}"
                ));
            }
        }
    }
    Ok(())
}

/// The order check of the mutation suite: `Ok` where native code cannot run (nothing to
/// compare), else [`ordered_stores`] on a fresh backend and recorder.
pub(crate) fn order_suite() -> Result<(), String> {
    let Some(mut be) = NativeBackend::for_evidence() else {
        return Ok(());
    };
    let rec = Recorder::start();
    ordered_stores(&mut be, &rec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::sb::mutants;

    fn rig() -> Option<(NativeBackend, Recorder)> {
        let be = NativeBackend::for_evidence();
        if be.is_none() {
            println!("skipped: this host cannot run native code (the fallback is asserted)");
            super::super::emit::testing::assert_fallback();
            return None;
        }
        be.map(|b| (b, Recorder::start()))
    }

    #[test]
    fn random_memory_instructions_equal_the_interpreter_on_the_log_bus() {
        let Some((mut be, rec)) = rig() else { return };
        let t = suite(&mut be, &rec, 0x10C0, 250, &FAMILIES).unwrap();
        println!("log-bus suite: {t:?}");
        assert_eq!(t.cases, 1500);
        assert!(t.completed >= 350, "too few native completions: {t:?}");
        assert!(t.loads >= 250 && t.stores >= 180, "{t:?}");
        assert!(t.multi >= 60, "the order was observable too rarely: {t:?}");
        assert!(
            t.stepped >= 60,
            "the slow path was exercised too rarely: {t:?}"
        );
    }

    #[test]
    fn the_fast_path_logs_what_a_directed_instruction_does_in_order() {
        let Some((mut be, rec)) = rig() else { return };
        let mut cpu = random_state(&mut Rng::new(5), true);
        cpu.r[0] = page_addr(RAM0) + 0x20;
        (cpu.r[1], cpu.r[2], cpu.r[3]) = (0xAAAA_0001, 0xBBBB_0002, 0xCCCC_0003);
        // stm r0!, {r1-r3}: three word stores, ascending
        let word = block(AL, false, false, true, true, 0, 0b1110);
        let c = case(&mut be, &rec, word, &cpu, 9).unwrap();
        assert_eq!(
            c,
            Case::Completed {
                loads: 0,
                stores: 3
            }
        );
        let want = [
            (kind::STORE32, page_addr(RAM0) + 0x20, 0xAAAA_0001, PC),
            (kind::STORE32, page_addr(RAM0) + 0x24, 0xBBBB_0002, PC),
            (kind::STORE32, page_addr(RAM0) + 0x28, 0xCCCC_0003, PC),
        ];
        assert_eq!(
            rec.entries(),
            want,
            "the recorder holds the last native run"
        );
    }

    #[test]
    fn a_slow_page_leaves_for_the_interpreter_with_nothing_logged() {
        let Some((mut be, rec)) = rig() else { return };
        for page in [HOOKED_R, UNMAPPED, UNMAPPED_HOOKED, CODE] {
            let mut cpu = random_state(&mut Rng::new(6), true);
            cpu.r[0] = page_addr(page) + 8;
            let ldr = 0xE590_1000; // ldr r1, [r0]
            let str_ = 0xE580_1000; // str r1, [r0]
            let c = case(&mut be, &rec, ldr, &cpu, 3).unwrap();
            let s = case(&mut be, &rec, str_, &cpu, 3).unwrap();
            // a load is refused by HOOK_R and unmapped pages, a store by HOOK_C and unmapped ones
            let (load_slow, store_slow) = (
                matches!(page, HOOKED_R | UNMAPPED | UNMAPPED_HOOKED),
                matches!(page, CODE | UNMAPPED | UNMAPPED_HOOKED),
            );
            assert_eq!(c == Case::Stepped, load_slow, "ldr page {page}: {c:?}");
            assert_eq!(s == Case::Stepped, store_slow, "str page {page}: {s:?}");
        }
    }

    #[test]
    fn wrong_store_order_is_caught_by_the_log_and_not_by_the_final_state() {
        let Some((mut be, rec)) = rig() else { return };
        ordered_stores(&mut be, &rec).expect("the unmutated lowerer");
        for id in [894, 895] {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mutants::with(id, || ordered_stores(&mut be, &rec))
            }));
            let err = match result {
                Ok(Err(e)) => e,
                Ok(Ok(())) => panic!("mutant {id} survived the log comparison"),
                Err(_) => panic!("mutant {id} panicked instead of being compared"),
            };
            assert!(err.contains("access logs differ"), "mutant {id}: {err}");
        }
    }

    #[test]
    fn the_suite_kills_the_order_mutants_by_random_sweeps_too() {
        let Some((mut be, rec)) = rig() else { return };
        for id in [894, 895] {
            let families: &[Family] = if id == 894 {
                &[Family::Stm]
            } else {
                &[Family::Double]
            };
            let r = mutants::with(id, || suite(&mut be, &rec, 0xBAD, 150, families));
            assert!(r.is_err(), "mutant {id} survived 150 random cases");
        }
    }
}
