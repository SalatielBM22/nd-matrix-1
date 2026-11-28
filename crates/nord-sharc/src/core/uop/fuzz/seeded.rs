//! Seeded bugs of the fixed-point handlers: wrong results that appear only at the integer edges.
//!
//! OWNER: W3-FUZZ. `verify::mutate::Mutant` perturbs a field whatever the handler did, so every
//! class shows in any case that runs the planted kind. The bugs of a real handler are not like
//! that: a saturation that returns the wrong constant shows only when an add overflows with ALUSAT
//! set, a rounding bug only on a tie, a multiplier bug only when the result leaves the 64-bit
//! window. A harness whose states never reach those places passes such a bug (review of
//! ymatrix1/nd-matrix-1#719: negative ALUSAT saturation returning `0x8000_0001` in
//! `exec/h_fixed/alu.rs` was found only by the `h_fixed` unit tests). Each [`Bug`] wraps the real
//! handler, reads the operands before and the result after, and changes the result only in the
//! situation of its name, as the seeded bug of the review did.
//!
//! The engine never produces a saturated value: a fixed-point uop whose effect sets an arithmetic
//! sticky bit returns `Slow` before it writes anything (`exec/h_fixed/mod.rs`, `run.rs`), and the
//! interpreter does the saturating add. A wrong constant in `limited()` is therefore unreachable
//! from any engine-level test (the `h_fixed` unit tests call the handler without the bail,
//! `run::forced`); the bug that the engine can have there is the bail that goes missing or is
//! decided wrongly. [`Bug::NegativeSaturation`] is that bug, with the wrong constant of the review.
//!
//! | Bug | Kinds | Wrong when |
//! |---|---|---|
//! | [`Bug::NegativeSaturation`] | add `0x201`, subtract `0x202` | the op overflows negative with ALUSAT set and IF TRUE: the handler does not bail, it writes `0x8000_0001` |
//! | [`Bug::HalfUp`] | average `0x209` | `x + y` is odd and the half is even: rounds up instead of half to even |
//! | [`Bug::MrTruncated`] | multiplier `0x270` | the multiplier result left the 64-bit window (an overflow, which the handler answers with a bail): the bail is gone and `MRx` is cut to 64 bits |
//!
//! Handlers are bare `extern "C"` pointers, so the real ones live in a thread-local table per bug,
//! like the wrappers of `verify::mutate`.
use super::plant::plant_kind;
use crate::core::float::MODE1_ALUSAT;
use crate::core::uop::exec::h_fixed::kinds::{nxy, XALU_BASE, XMUL_K};
use crate::core::uop::types::{Exit, Handler, Uop, UopCtx};
use crate::core::Core;
use std::cell::RefCell;

/// Sticky bit AOS (`core/fixed_alu.rs::STKY_AOS`, VERIFIED there by `add_overflow_...`).
const STKY_AOS: u32 = 1 << 2;

/// A seeded bug.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bug {
    NegativeSaturation,
    HalfUp,
    MrTruncated,
}

impl Bug {
    pub const ALL: [Bug; 3] = [Bug::NegativeSaturation, Bug::HalfUp, Bug::MrTruncated];

    /// The uop kinds the bug is planted in (the instructions that can show it).
    pub fn kinds(self) -> &'static [u16] {
        match self {
            Bug::NegativeSaturation => &[XALU_BASE + 0x01, XALU_BASE + 0x02],
            Bug::HalfUp => &[XALU_BASE + 0x09],
            Bug::MrTruncated => &[XMUL_K],
        }
    }

    /// The fields of the comparator the bug can show in first (`ExactDiff::field`): the result, and
    /// for the two bugs that skip a bail the sticky bit the interpreter latches and the handler
    /// does not.
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Bug::NegativeSaturation => &["r", "stky"],
            Bug::HalfUp => &["r"],
            Bug::MrTruncated => &["stky", "mr"],
        }
    }

    /// The thread-local table of this bug's real handlers.
    fn table(self) -> &'static std::thread::LocalKey<RefCell<Vec<(u16, Handler)>>> {
        match self {
            Bug::NegativeSaturation => &NEGATIVE,
            Bug::HalfUp => &HALF_UP,
            Bug::MrTruncated => &MR_TRUNCATED,
        }
    }

    /// Plants the bug in `core`: the hook of a `Scenario` (one function per bug).
    pub fn plant(self, core: &mut Core) {
        let wrapper: Handler = match self {
            Bug::NegativeSaturation => negative_saturation,
            Bug::HalfUp => half_up,
            Bug::MrTruncated => mr_truncated,
        };
        for k in self.kinds() {
            plant_kind(core, *k, |real| {
                self.table().with(|t| {
                    let mut t = t.borrow_mut();
                    t.retain(|e| e.0 != *k);
                    t.push((*k, real));
                });
                wrapper
            });
        }
    }
}

/// The hook of each bug as a plain function pointer (a `Scenario` field).
pub(super) fn hook(b: Bug) -> fn(&mut Core) {
    match b {
        Bug::NegativeSaturation => |c| Bug::NegativeSaturation.plant(c),
        Bug::HalfUp => |c| Bug::HalfUp.plant(c),
        Bug::MrTruncated => |c| Bug::MrTruncated.plant(c),
    }
}

thread_local! {
    /// `(kind, real handler)` of the kinds of each bug planted on this thread. One table per bug,
    /// looked up by kind: a wrapper is a bare function and cannot be told from another by its
    /// address on every platform (two casts of one function gave two addresses on macOS CI).
    static NEGATIVE: RefCell<Vec<(u16, Handler)>> = const { RefCell::new(Vec::new()) };
    static HALF_UP: RefCell<Vec<(u16, Handler)>> = const { RefCell::new(Vec::new()) };
    static MR_TRUNCATED: RefCell<Vec<(u16, Handler)>> = const { RefCell::new(Vec::new()) };
}

thread_local! {
    /// The handlers of the fixed-point family without the bail, by kind.
    static FORCED: Vec<Handler> = crate::core::uop::exec::h_fixed::forced_table();
}

/// Runs the real handler and hands the state before, the uop and the exit to `bug`, which changes
/// the core and returns the exit to report.
/// SAFETY: `ctx` and `u` are the live pointers of the dispatch loop.
unsafe fn run(
    ctx: *mut UopCtx,
    u: *const Uop,
    of: Bug,
    bug: impl FnOnce(&mut Core, &Core, &Uop, u32) -> u32,
) -> u32 {
    let kind = (*u).h;
    let real = of
        .table()
        .with(|t| t.borrow().iter().find(|e| e.0 == kind).map(|e| e.1));
    let Some(h) = real else {
        return Exit::Slow as u32;
    };
    let core = &mut *(*ctx).core;
    let before = snapshot(core);
    let exit = h(ctx, u);
    bug(&mut *(*ctx).core, &before, &*u, exit)
}

/// The part of the core the bugs read before the handler runs.
fn snapshot(c: &Core) -> Core {
    let mut s = Core::new(&[]);
    s.r = c.r;
    s.mr = c.mr;
    s.mode1 = c.mode1;
    s.sys.stky = c.sys.stky;
    s
}

unsafe extern "C" fn negative_saturation(ctx: *mut UopCtx, u: *const Uop) -> u32 {
    run(ctx, u, Bug::NegativeSaturation, |c, before, u, exit| {
        let (n, x, y) = nxy(u.a);
        let (rx, ry) = (before.r[usize::from(x)], before.r[usize::from(y)]);
        let exact = if u.h == XALU_BASE + 0x01 {
            i64::from(rx as i32) + i64::from(ry as i32)
        } else {
            i64::from(rx as i32) - i64::from(ry as i32)
        };
        let unconditional = u.b & 31 == 31;
        if exit == Exit::Slow as u32
            && unconditional
            && exact < i64::from(i32::MIN)
            && before.mode1 & MODE1_ALUSAT != 0
        {
            c.r[usize::from(n)] = 0x8000_0001; // the bail is gone and the constant is wrong
            return Exit::Ok as u32;
        }
        exit
    })
}

unsafe extern "C" fn half_up(ctx: *mut UopCtx, u: *const Uop) -> u32 {
    run(ctx, u, Bug::HalfUp, |c, before, u, exit| {
        let (n, x, y) = nxy(u.a);
        let sum =
            i64::from(before.r[usize::from(x)] as i32) + i64::from(before.r[usize::from(y)] as i32);
        // odd sum, even half: the exact average is `k + 1/2` with `k` even, which rounds down
        if exit == Exit::Ok as u32 && sum & 3 == 1 && c.r[usize::from(n)] == (sum >> 1) as u32 {
            c.r[usize::from(n)] = c.r[usize::from(n)].wrapping_add(1);
        }
        exit
    })
}

unsafe extern "C" fn mr_truncated(ctx: *mut UopCtx, u: *const Uop) -> u32 {
    // the multiplier overflow raises a sticky bit, so the real handler bails before it writes;
    // the bug runs the handler without the bail (the table of the `h_fixed` tests) and cuts MR
    let exit = run(ctx, u, Bug::MrTruncated, |_, _, _, exit| exit);
    if exit != Exit::Slow as u32 {
        return exit;
    }
    let forced = FORCED.with(|f| f.get(usize::from((*u).h)).copied());
    let Some(forced) = forced else {
        return exit;
    };
    let before = snapshot(&*(*ctx).core);
    let exit = forced(ctx, u);
    let c = &mut *(*ctx).core;
    if exit == Exit::Ok as u32 {
        for k in 0..2 {
            if c.mr[k] != before.mr[k] && i64::try_from(c.mr[k]).is_err() {
                c.mr[k] = i128::from(c.mr[k] as i64);
            }
        }
    }
    exit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::config::UopConfig;
    use crate::core::uop::verify::compare::exact_diff;
    use crate::core::uop::verify::gen::{core_with_code, CODE_PC};

    /// `IF TRUE R3 = R1 + R2` (fixed add, op 0x01, kind 0x201): `013e`, then the compute word
    /// `0x1312` (op 0x01, n 3, x 1, y 2). The same parcels the other fuzz files call `FADD`: they
    /// lower to the fixed-point add kind.
    const ADD: [u16; 3] = [0x013e, 0x0000, 0x1312];

    fn pair(bug: Bug) -> (Core, Core) {
        let (mut want, mut got) = (core_with_code(&ADD), core_with_code(&ADD));
        got.enable_uop(UopConfig::default(), &[(CODE_PC, CODE_PC + 3)])
            .unwrap();
        bug.plant(&mut got);
        for c in [&mut want, &mut got] {
            c.irq.due = u64::MAX; // the first step of a fresh core would go through `Core::step`
            c.mode1 |= MODE1_ALUSAT;
            c.r[1] = 0x8000_0000;
            c.r[2] = 0xFFFF_FFFF;
        }
        (want, got)
    }

    #[test]
    fn the_negative_saturation_bug_shows_only_on_a_negative_overflow_with_alusat() {
        let (mut want, mut got) = pair(Bug::NegativeSaturation);
        want.run(1);
        got.run_uop(1);
        assert_eq!(want.r[3], 0x8000_0000, "the interpreter saturates");
        assert_eq!(
            got.r[3], 0x8000_0001,
            "the seeded bug: no bail, wrong constant"
        );
        assert_eq!(exact_diff(&want, &got).map(|d| d.field), Some("r"));
        // no overflow, or ALUSAT clear: the bug does not show
        for (r1, alusat) in [(5u32, true), (0x8000_0000, false)] {
            let (mut want, mut got) = pair(Bug::NegativeSaturation);
            for c in [&mut want, &mut got] {
                c.r[1] = r1;
                c.mode1 = (c.mode1 & !MODE1_ALUSAT) | (MODE1_ALUSAT * u32::from(alusat));
            }
            want.run(1);
            got.run_uop(1);
            assert_eq!(exact_diff(&want, &got), None, "{r1:#x} alusat {alusat}");
        }
    }

    #[test]
    fn every_bug_names_kinds_the_engine_registers_and_a_field_of_the_comparator() {
        use crate::core::uop::verify::compare::FIELDS;
        let registered = super::super::kinds::registered();
        for b in Bug::ALL {
            assert!(!b.kinds().is_empty() && b.kinds().iter().all(|k| registered.contains(k)));
            assert!(b.fields().iter().all(|f| FIELDS.contains(f)), "{b:?}");
        }
    }
}
