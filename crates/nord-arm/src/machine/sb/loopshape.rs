//! OWNER: W3-LOOP. Loop shapes of a trace and the closed-form skip of counted loops, tier 2.
//!
//! Spec (`docs/specs/arm0-superblocks.md` section 5.1): [`classify`] looks at the uops of a trace
//! that ends in `LOOP_BACK` once, when [`super::Sb::from_parts`] assembles it, and names its
//! shape. The executor (`exec_flow.rs`, `LOOP_BACK` arm) calls [`skip`] after every completed lap.
//!
//! | Shape | Body (the uops before `LOOP_BACK`) | Closed form |
//! |---|---|---|
//! | [`LoopShape::Counted`] | `add/sub rc,rc,#k` then `cmp rc,#T` and a guard on EQ (loop `bne`) or CS (up-counting `blo`), unfused or fused (`CMP_GUARD_I`); or `adds/subs rc,rc,#k` and a guard on EQ (`T = 0`) | `j` laps at once: `rc += j * step`, `acc += j * lap` |
//! | [`LoopShape::Poll`] | one plain load into `rd`, a compare or test of `rd`, a guard (`ldr/cmp/bne`) | none here: whether the load is a pure read is the idle rule's question (`loopwatch.rs`); the executor keeps iterating |
//! | [`LoopShape::Other`] | anything else | none |
//!
//! # Why the closed form is exact
//!
//! A `Counted` body is two or three register-only uops (no memory, no `GENERIC`, no `PRED`, no
//! `r15`): it writes `rc` and the four flags, nothing else, and the guard leaves or continues
//! on a function of `rc` alone. So a lap that continues is `rc := rc + step` and a flag
//! recomputation, and `j` continuing laps are `rc := rc + j * step` followed by the flags of the
//! next lap, which the executor computes by running that lap for real: [`skip`] always leaves
//! room for one more lap in the budget (the same `left >= acc + n_guest` test `LOOP_BACK` makes),
//! so the flags written back at the exit are the interpreter's. The laps skipped are only those
//! before the first exit and before `rc` wraps ([`Counted::safe_laps`]); the wrap and the exit
//! lap run natively. Budget, `until`/`stop` and invalidation are unchanged: the trace was entered
//! under I7, a body without a store cannot go stale, and the skipped laps retire exactly
//! `j * lap` instructions (`Exit::done` of the `LoopBack` exit, `lap`).
//!
//! # Counters (deterministic, test builds only)
//!
//! [`stats`] reports the uops the executor dispatched and the laps it skipped on this thread
//! since the last [`stats_reset`]; [`without_skip`] runs a closure with the closed form off, so
//! one program gives the "before" and "after" figures of the spec rows. Nothing of this exists
//! in a non-test build.
//!
//! # Mutation sites (L5, ids `640..=646`)
//!
//! [`MUTANTS`] lists them; `loopshape/kills.rs` kills each with the suites it names.

use super::uop::{k, Exit, ExitKind, Uop};

#[cfg(test)]
mod cases;
#[cfg(test)]
mod diff;
#[cfg(test)]
mod kills;

/// The closed-form data of a counted loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counted {
    /// The counter register (`0..=14`).
    pub reg: u8,
    /// The counter falls by `step` per lap (else it rises).
    pub down: bool,
    /// `k` of `add/sub rc,rc,#k` (non-zero).
    pub step: u32,
    /// `T`: the value the counter is compared with (0 for `subs`).
    pub limit: u32,
    /// The loop leaves when the counter reaches `limit` or more (unsigned, up-counting); else
    /// when it equals `limit`.
    pub at_least: bool,
    /// Guest instructions of one lap (`Exit::done` of the `LoopBack` exit).
    pub lap: u16,
}

/// What a trace that ends in `LOOP_BACK` is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopShape {
    /// No closed form.
    #[default]
    Other,
    /// `subs/bne`, `add/cmp/bne`, `add/cmp/blo` (module docs).
    Counted(Counted),
    /// `ldr/cmp/bne` (module docs): a candidate for the idle rule, never skipped here.
    Poll,
}

/// `(id, name)` of the mutation sites of this file (block `640..=649`; 647 to 649 are in
/// `loopwatch.rs`).
#[cfg(test)]
pub(crate) const MUTANTS: &[(u32, &str)] = &[
    (640, "loopshape: a falling counter is moved up"),
    (
        641,
        "loopshape: the lap that reaches the limit is skipped too",
    ),
    (642, "loopshape: the skip ignores the budget room"),
    (643, "loopshape: the skipped laps are not counted"),
    (644, "loopshape: a rising counter may wrap"),
    (645, "loopshape: a body with an extra uop is accepted"),
    (
        646,
        "loopshape: an at-least exit is treated as an equality exit",
    ),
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

/// VERIFIED: ARM condition field EQ = 0 (`uop::holds`, `COND_MASK`): the guard of `bne` exits on
/// EQ. Checked by `subs_bne_is_a_falling_counter_to_zero` and the sweeps of `loopshape/diff.rs`.
const EQ: u8 = 0;
/// VERIFIED: ARM condition field CS = 2 (`uop::holds`, `COND_MASK`): the guard of `blo` exits on
/// CS (carry set, unsigned higher or same). Checked by
/// `add_cmp_bne_and_blo_unfused_and_fused_are_rising_counters` and the `blo` cases of
/// `loopshape/diff.rs`.
const CS: u8 = 2;
/// VERIFIED: generic data-processing ids `form * 32 + opcode * 2 + s` with SUB = 2, ADD = 4
/// (`uop/k.rs`, `the_generic_dp_ids_match_the_predecode_handler_ids`), form 0 = rotated immediate.
const SUBS_IMM: u8 = k::dp(0, 2, true);
const ADDS_IMM: u8 = k::dp(0, 4, true);

/// Register fields of a loop uop are `0..=14` (I2: no uop names `r15`).
fn gp(r: u8) -> bool {
    r < 15
}

/// `(reg, down, step, flags_set)` of `add/sub rc,rc,#k` (specialised, or generic with S).
fn update(u: &Uop) -> Option<(u8, bool, u32, bool)> {
    let (down, s) = match u.kind {
        k::SUB_IMM => (true, false),
        k::ADD_IMM => (false, false),
        SUBS_IMM => (true, true),
        ADDS_IMM => (false, true),
        _ => return None,
    };
    (u.rd == u.rn && gp(u.rd) && u.imm != 0).then_some((u.rd, down, u.imm, s))
}

/// The shape of the trace with `uops` and `exits` (module docs). `Other` for a trace without a
/// `LOOP_BACK` at its end.
pub fn classify(uops: &[Uop], exits: &[Exit]) -> LoopShape {
    let Some((last, body)) = uops.split_last() else {
        return LoopShape::Other;
    };
    if last.kind != k::LOOP_BACK {
        return LoopShape::Other;
    }
    let Some(e) = exits
        .get(last.exit_idx())
        .filter(|e| e.kind == ExitKind::LoopBack)
    else {
        return LoopShape::Other;
    };
    if e.done == 0 {
        return LoopShape::Other;
    }
    if let Some(c) = counted(body, e.done) {
        return LoopShape::Counted(c);
    }
    if poll(body) {
        return LoopShape::Poll;
    }
    LoopShape::Other
}

fn counted(body: &[Uop], lap: u16) -> Option<Counted> {
    let (u, rest) = body.split_first()?;
    let (reg, down, step, s) = update(u)?;
    // the test: (limit, exit condition) read from what follows the update
    let (limit, cond) = match (s, rest) {
        (true, [g]) if g.kind == k::GUARD => (0, g.cond),
        (false, [c]) if c.kind == k::CMP_GUARD_I && c.rn == reg => (c.imm, c.cond),
        (false, [c, g]) if c.kind == k::CMP_IMM && c.rn == reg && g.kind == k::GUARD => {
            (c.imm, g.cond)
        }
        // a body with an extra uop is not a counter (the mutant accepts it)
        (true, [g, ..]) if mutant(645) && g.kind == k::GUARD => (0, g.cond),
        _ => return None,
    };
    let at_least = match cond {
        EQ => false,
        CS if !down && !s => true,
        _ => return None,
    };
    Some(Counted {
        reg,
        down,
        step,
        limit,
        at_least,
        lap,
    })
}

/// `ldr rd,[..] ; cmp/tst rd,.. ; guard` with the base left alone.
fn poll(body: &[Uop]) -> bool {
    let Some((ld, rest)) = body.split_first() else {
        return false;
    };
    let plain = matches!(
        ld.kind,
        k::LDR_IMM | k::LDRB_IMM | k::LDR_REG | k::LDRB_REG | k::LDRH | k::LDRSH | k::LDRSB
    );
    // `rs` bit 2 = write-back; a register offset or a register that is also the base changes
    // state besides the loaded value
    if !plain || !gp(ld.rd) || ld.rs & 4 != 0 || ld.rd == ld.rn {
        return false;
    }
    let reg_offset = matches!(ld.kind, k::LDR_REG | k::LDRB_REG) || ld.rs & 8 != 0;
    if reg_offset && ld.rd == ld.rm {
        return false;
    }
    match rest {
        [c] => matches!(c.kind, k::CMP_GUARD_I | k::CMP_GUARD_R | k::TST_GUARD_I) && c.rn == ld.rd,
        [c, g] => {
            matches!(c.kind, k::CMP_IMM | k::CMP_REG | k::TST_IMM | k::TST_REG)
                && c.rn == ld.rd
                && g.kind == k::GUARD
        }
        _ => false,
    }
}

impl Counted {
    /// How many laps from counter value `c0` are certain to continue without the counter
    /// wrapping: after them the counter is `c0 + j * step` (or minus) and the next lap, which
    /// the executor runs for real, is the first that can leave or wrap.
    pub fn safe_laps(&self, c0: u32) -> u64 {
        let (c0, k, t) = (u64::from(c0), u64::from(self.step), u64::from(self.limit));
        if self.down {
            // the counter reaches `t` after (c0 - t) / k laps when k divides the distance
            let to_zero = c0 / k;
            if t < c0 && (c0 - t) % k == 0 {
                (c0 - t) / k - u64::from(!mutant(641))
            } else {
                to_zero
            }
        } else if self.at_least && !mutant(646) {
            // continues while the counter stays below `t`
            if t > c0 {
                (t - c0 - 1) / k
            } else {
                0
            }
        } else {
            let to_wrap = if mutant(644) {
                u64::from(u32::MAX)
            } else {
                (u64::from(u32::MAX) - c0) / k
            };
            if t > c0 && (t - c0) % k == 0 {
                (t - c0) / k - u64::from(!mutant(641))
            } else {
                to_wrap
            }
        }
    }

    /// The counter after `j` laps.
    fn advance(&self, c0: u32, j: u64) -> u32 {
        let d = (j as u32).wrapping_mul(self.step);
        if self.down != mutant(640) {
            c0.wrapping_sub(d)
        } else {
            c0.wrapping_add(d)
        }
    }
}

/// After a completed lap of a continuing loop: skip as many whole laps as are certain to
/// continue and leave room for one real lap in the budget, move the counter, and return the
/// guest instructions the skipped laps retire (to be added to the lap accumulator). `left` is the
/// budget at entry, `acc` the instructions of the laps completed so far (this one included),
/// `n_guest` the longest path of the trace (what a lap needs).
#[inline]
pub fn skip(shape: &LoopShape, r: &mut [u32; 16], left: u64, acc: u64, n_guest: u16) -> u64 {
    let LoopShape::Counted(c) = shape else {
        return 0;
    };
    #[cfg(test)]
    if SKIP_OFF.with(std::cell::Cell::get) {
        return 0;
    }
    let lap = u64::from(c.lap);
    let room = if mutant(642) {
        u64::MAX / lap
    } else {
        (left.saturating_sub(acc).saturating_sub(u64::from(n_guest))) / lap
    };
    let j = room.min(c.safe_laps(r[c.reg as usize]));
    if j == 0 {
        return 0;
    }
    r[c.reg as usize] = c.advance(r[c.reg as usize], j);
    #[cfg(test)]
    SKIPPED_LAPS.with(|n| n.set(n.get() + j));
    if mutant(643) {
        0
    } else {
        j * lap
    }
}

#[cfg(test)]
thread_local! {
    static SKIP_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SKIPPED_LAPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static DISPATCHED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Count one dispatched uop (called by `exec::run_sb`; test builds only).
#[cfg(test)]
#[inline(always)]
pub(super) fn note_dispatch() {
    DISPATCHED.with(|n| n.set(n.get() + 1));
}

/// `(uops dispatched, laps skipped)` on this thread since [`stats_reset`].
#[cfg(test)]
pub(crate) fn stats() -> (u64, u64) {
    (
        DISPATCHED.with(std::cell::Cell::get),
        SKIPPED_LAPS.with(std::cell::Cell::get),
    )
}

#[cfg(test)]
pub(crate) fn stats_reset() {
    DISPATCHED.with(|n| n.set(0));
    SKIPPED_LAPS.with(|n| n.set(0));
}

/// Run `f` with the closed form switched off on this thread (the "before" of the counters).
#[cfg(test)]
pub(crate) fn without_skip<R>(f: impl FnOnce() -> R) -> R {
    let was = SKIP_OFF.with(|s| s.replace(true));
    let r = f();
    SKIP_OFF.with(|s| s.set(was));
    r
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn a_trace_without_a_loop_back_at_its_end_is_other() {
        assert_eq!(classify(&[], &[]), LoopShape::Other);
        let exit = Uop::exit(0, 0x1000);
        let exits = [Exit::new(ExitKind::Direct, 1, 0x1000, 0x1004)];
        assert_eq!(classify(&[exit], &exits), LoopShape::Other);
        // a LOOP_BACK whose exit is not a LoopBack exit, or covers no instruction
        let mut back = Uop::new(k::LOOP_BACK, 0x1000);
        back.rs = 0;
        assert_eq!(classify(&[back], &exits), LoopShape::Other);
        let zero = [Exit::new(ExitKind::LoopBack, 0, 0x1000, 0x1000)];
        assert_eq!(classify(&[back], &zero), LoopShape::Other);
        assert_eq!(LoopShape::default(), LoopShape::Other);
    }

    #[test]
    fn the_sites_are_in_the_block_of_this_file() {
        assert!(MUTANTS.iter().all(|(id, _)| (640..=646).contains(id)));
        assert!(
            MUTANTS.iter().all(|(id, _)| !mutant(*id)),
            "off outside a mutant run"
        );
    }
}
