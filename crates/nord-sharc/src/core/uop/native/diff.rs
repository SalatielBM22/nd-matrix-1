//! The differential harness of the native tier: three cores run the same program from the same
//! state, the interpreter (`Core::run`, the oracle), Tier 1 (`run_uop`) and Tier 2 (`run_uop` on a
//! core whose blocks were compiled), and are compared with `exact_diff` after every slice.
//!
//! OWNER: W4-NCORE (test build only). It reuses the generators and the comparator of `verify/`
//! read-only (`gen`, `compare`). The slices are the budget expiries: a slice ends where `run_uop`
//! runs out of steps, which is inside a block whenever the slice is shorter than the block, so
//! the entry guard sends the block to the checked loop and the native function either does not
//! run (`room < steps`) or hands over (`DEOPT`); the slice lengths are drawn so that every
//! position inside a block is an expiry somewhere.
//!
//! A case is exact only if it also ran something: [`Outcome::exercised`] is true when the native
//! tier executed uops, and the family tests assert it per family (a program that lowers to
//! nothing proves nothing, as in `verify::fuzz::DiffRun`).
use super::cache::NativeStats;
use super::install::NativeReport;
use super::mutant::{self, NMutant};
use crate::core::uop::config::{UopConfig, UopStats};
use crate::core::uop::verify::compare::exact_diff;
use crate::core::uop::verify::gen::{core_with_code, fill_state, Rng, CODE_PC};
use crate::core::Core;

/// Prepares the start state of one core from the case seed (the same call on all three cores).
pub(crate) type Prep = fn(&mut Core, &mut Rng);

/// One differential case.
#[derive(Clone)]
pub(crate) struct Case {
    pub program: Vec<u16>,
    pub seed: u64,
    pub simd: bool,
    /// `native::FAM_*` bits of the native core.
    pub families: u32,
    /// Slice lengths in steps; the case runs them in order (the last one repeated if `repeat`).
    pub slices: Vec<u64>,
    pub prep: Option<Prep>,
    /// The pass idle pc handed to both engines (`uop_set_stop_pc` before arming).
    pub stop_pc: Option<u32>,
    /// `(cycle, vector)` interrupts scheduled on all three cores (with `arm_irq` state).
    pub irq: Vec<(u64, u8)>,
    pub mutant: Option<NMutant>,
    /// Short words of the program the engines translate (all of it when `None`); the rest is
    /// code only the interpreter runs.
    pub translate_len: Option<u32>,
    /// Applied to the engine cores after arming (the arm resets the engine state).
    pub post: Option<Prep>,
}

impl Case {
    pub fn new(program: Vec<u16>, seed: u64, simd: bool, families: u32, steps: u64) -> Case {
        Case {
            program,
            seed,
            simd,
            families,
            slices: vec![steps],
            prep: None,
            stop_pc: None,
            irq: Vec::new(),
            mutant: None,
            translate_len: None,
            post: None,
        }
    }

    /// Slices of random length `1..=max` summing to `steps`.
    pub fn sliced(mut self, steps: u64, max: u32) -> Case {
        let mut rng = Rng::new(self.seed ^ 0x51_1CE5);
        let (mut left, mut v) = (steps, Vec::new());
        while left > 0 {
            let n = u64::from(1 + rng.below(max)).min(left);
            v.push(n);
            left -= n;
        }
        self.slices = v;
        self
    }
}

/// What one case found and did.
#[derive(Debug)]
pub(crate) struct Outcome {
    /// The first difference, as text, or `None` when all three cores agreed after every slice.
    pub diff: Option<String>,
    pub native: NativeStats,
    pub install: NativeReport,
    pub t1: UopStats,
    pub steps: u64,
}

impl Outcome {
    /// Whether generated code ran at least one uop.
    pub fn exercised(&self) -> bool {
        self.native.attempted > 0
    }
}

/// Where the interrupt service routine of `arm_irq` sits.
pub(crate) const ISR: u32 = CODE_PC + 0x400;
const IVT: u32 = 0x4000;

/// Interrupt vectors that all jump to an `RTI` at [`ISR`], and the enables (the same state as the
/// fuzz `arm_interrupts`, which is private to that directory).
pub(crate) fn arm_irq(c: &mut Core) {
    use crate::core::interrupts::{IRPTEN, NESTM, VECTOR_PARCELS};
    use crate::core::support::load;
    c.set_ivt_base(IVT);
    let w = 0x063e_0000_0000u64 | u64::from(ISR);
    for v in 0..42 {
        let at = IVT + VECTOR_PARCELS * v;
        load(c, at, &[w as u16, (w >> 16) as u16, (w >> 32) as u16]);
    }
    load(c, ISR, &[0x0b3e, 0x0000, 0x0000]); // RTI
    c.mode1 = (c.mode1 | IRPTEN) & !NESTM;
    c.imask = !(0xF << 23);
}

fn build(case: &Case, native: bool, tier1: bool) -> Result<(Core, NativeReport), String> {
    let mut c = core_with_code(&case.program);
    fill_state(&mut c, &mut Rng::new(case.seed), case.simd);
    let mut rng = Rng::new(case.seed ^ 0xD0_0D);
    if let Some(p) = case.prep {
        p(&mut c, &mut rng);
    }
    if !case.irq.is_empty() {
        arm_irq(&mut c);
        for &(at, v) in &case.irq {
            c.schedule_interrupt(at, v);
        }
    }
    c.irq.due = if case.irq.is_empty() {
        u64::MAX
    } else {
        c.irq.due
    };
    let mut rep = NativeReport::default();
    if native || tier1 {
        let len = case.translate_len.unwrap_or(case.program.len() as u32);
        let ranges: Vec<(u32, u32)> = std::iter::once((CODE_PC, CODE_PC + len))
            .chain((!case.irq.is_empty()).then_some((ISR, ISR + 3)))
            .collect();
        if let Some(pc) = case.stop_pc {
            c.uop_set_stop_pc(Some(pc));
        }
        let cfg = UopConfig {
            native,
            families: case.families,
            ..UopConfig::default()
        };
        if native {
            rep = c
                .enable_uop_native(cfg, &ranges)
                .map_err(|e| format!("{e:?}"))?
                .1;
        } else {
            c.enable_uop(cfg, &ranges).map_err(|e| format!("{e:?}"))?;
        }
        if let Some(p) = case.post {
            p(&mut c, &mut Rng::new(case.seed ^ 0x9057));
        }
    }
    Ok((c, rep))
}

/// Runs `case` on the three cores.
pub(crate) fn run_case(case: &Case) -> Outcome {
    let go = || {
        let (mut a, _) = build(case, false, false).expect("interpreter core");
        let (mut b, _) = build(case, false, true).expect("tier 1 core");
        let (mut c, install) = build(case, true, false).expect("native core");
        // a block the module could not compile would silently run in Tier 1 and the case would
        // prove nothing about native code
        assert_eq!(
            (install.refused, install.table_full),
            (0, 0),
            "native install refused blocks: {install:?}"
        );
        let mut diff = None;
        let mut steps = 0;
        for (k, n) in case.slices.iter().enumerate() {
            let (fa, fb, fc) = (a.run(*n), b.run_uop(*n), c.run_uop(*n));
            steps += n;
            let faults = (format!("{fa:?}"), format!("{fb:?}"), format!("{fc:?}"));
            diff = if faults.0 != faults.1 || faults.0 != faults.2 {
                Some(format!(
                    "fault: interp {} tier1 {} native {}",
                    faults.0, faults.1, faults.2
                ))
            } else if let Some(d) = exact_diff(&a, &b) {
                Some(format!("tier 1 differs from the interpreter: {d:?}"))
            } else if let Some(d) = exact_diff(&a, &c) {
                Some(format!("native differs from the interpreter: {d:?}"))
            } else if let Some(d) = engine_differs(&b, &c) {
                Some(d)
            } else {
                logs_differ(&a, &c)
            };
            if let Some(d) = &mut diff {
                *d = format!("{d} (slice {k} of {:?}, {steps} steps)", case.slices);
                break;
            }
        }
        Outcome {
            diff,
            native: c.uop_native_stats(),
            install,
            t1: b.uop_stats(),
            steps,
        }
    };
    match case.mutant {
        Some(m) => mutant::with(m, go),
        None => go(),
    }
}

/// What the engine itself did, which `exact_diff` does not read: Tier 1 and native run the same
/// blocks through the same driver, so every counter (blocks, uops, steps, each exit kind, guard
/// failures, self-modifying code) and the invalidation state must be equal. A guard that is
/// dropped from an inline body is often invisible in the registers (a store that should have
/// reported self-modified code, left a code page unmarked, or hit a flag already set) and shows
/// here.
fn engine_differs(t1: &Core, nat: &Core) -> Option<String> {
    // `steps_native` is the one counter that differs by definition
    let (mut a, mut b) = (t1.uop_stats(), nat.uop_stats());
    (a.steps_native, b.steps_native) = (0, 0);
    if a != b {
        return Some(format!("engine counters: tier 1 {a:?} native {b:?}"));
    }
    let (fa, fb) = (
        (t1.uop_run.flags, t1.uop_run.dirty),
        (nat.uop_run.flags, nat.uop_run.dirty),
    );
    (fa != fb).then(|| format!("invalidation state (flags, dirty): tier 1 {fa:?} native {fb:?}"))
}

/// The access logs the comparator does not read: the write and read watch hits (a guard that
/// lets a watched access through the fast path loses its log entry, which `exact_diff` cannot
/// see in the registers).
fn logs_differ(a: &Core, c: &Core) -> Option<String> {
    if a.watch_hits != c.watch_hits || a.watch_addrs != c.watch_addrs {
        return Some(format!(
            "write watch log: interp {:?} native {:?}",
            a.watch_hits, c.watch_hits
        ));
    }
    (a.rwatch_hits != c.rwatch_hits).then(|| {
        format!(
            "read watch log: interp {:?} native {:?}",
            a.rwatch_hits, c.rwatch_hits
        )
    })
}

/// Collects the outcomes of `it`. With `stop_at_diff` (a mutant is planted: the test only asks
/// whether some case sees it) the run ends at the first difference, which keeps the mutant tests
/// to a fraction of the cases a clean run needs.
pub(crate) fn collect_cases(it: impl Iterator<Item = Outcome>, stop_at_diff: bool) -> Vec<Outcome> {
    let mut v = Vec::new();
    for o in it {
        let found = o.diff.is_some();
        v.push(o);
        if stop_at_diff && found {
            break;
        }
    }
    v
}

/// Cases per test: `NORD_UOP_FUZZ_N` (the knob of `verify::fuzz`) capped by `max`, so the default
/// debug run stays short and the release gate can raise it.
pub(crate) fn cases(max: u32) -> u32 {
    crate::core::uop::verify::fuzz::iterations().min(max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::verify::gen::PROGRAM_POOL;

    #[test]
    fn a_nop_program_runs_natively_and_agrees_on_all_three_cores() {
        let o = run_case(&Case::new(vec![0x0001; 8], 3, false, 0, 8));
        assert_eq!(o.diff, None);
        assert!(o.exercised(), "{o:?}");
        assert_eq!(o.native.attempted, 8);
        assert_eq!((o.native.inline_uops, o.native.handler_calls), (0, 8));
    }

    #[test]
    fn sliced_cases_cover_every_budget_expiry_and_sum_to_the_steps() {
        let c = Case::new(vec![0x0001; 8], 1, false, 0, 40).sliced(40, 5);
        assert_eq!(c.slices.iter().sum::<u64>(), 40);
        assert!(c.slices.iter().all(|n| (1..=5).contains(n)));
        assert!(c.slices.len() >= 8);
        let o = run_case(&c);
        assert_eq!(o.diff, None);
        assert_eq!(o.steps, 40);
    }

    #[test]
    fn call_threaded_native_blocks_equal_the_interpreter_on_the_shared_pool() {
        let mut ran = 0;
        for k in 0..cases(40) {
            let seed = 0xC0DE + u64::from(k);
            let mut rng = Rng::new(seed);
            let n = 1 + rng.below(10) as usize;
            let p = crate::core::uop::verify::gen::random_program_from(&mut rng, PROGRAM_POOL, n);
            let steps = (n as u64) * 3;
            let case = Case::new(p, seed, rng.below(2) == 1, 0, steps).sliced(steps, 7);
            let o = run_case(&case);
            assert_eq!(o.diff, None, "case {seed:#x}");
            ran += u64::from(o.exercised());
        }
        assert!(ran > 0, "no case reached generated code");
    }

    #[test]
    fn a_planted_wrong_done_count_is_seen_by_the_comparison() {
        // the mutant adds one step at every exit but the end of the block: a slice that ends
        // inside a block (budget expiry) shows it in `steps`
        let mut case = Case::new(vec![0x0001; 8], 3, false, 0, 40).sliced(40, 5);
        case.mutant = Some(NMutant::DoneOffByOne);
        // a NOP block never exits early, so give it a jump out of the block's middle
        case.program = {
            let mut p = vec![0x0001; 3];
            p.extend(crate::core::uop::exec::h_flow::enc::jump(
                31, CODE_PC, false, false,
            ));
            p
        };
        let o = run_case(&case);
        assert!(
            o.diff.is_some(),
            "the off-by-one exit goes unnoticed: {o:?}"
        );
    }
}
