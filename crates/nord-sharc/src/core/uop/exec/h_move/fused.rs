//! Moves with a compute in parallel (types 3a, 4a and 5a with a compute field): one uop that runs
//! the transfer and the compute of one instruction, in the interpreter's order.
//!
//! OWNER: W2-DRIVE (perf round 1). Before this file a move with a compute was an `Interp` uop, and
//! on ORG Core2 that was 37% of the steps of a pass (profile in `docs/specs/sharc-uop.md` section
//! 11): the compute families could not run next to a move. The uop here carries the move's
//! operands (the layout of the plain kind, see `layout::fuse_operands`) and the handler kind,
//! operand and condition-free form of the compute, which the lowering took from the compute
//! families themselves (`FloatFamily`, `FixedFamily`): the compute runs through the same handler
//! the instruction would have as a uop of its own, so the compute needs no second implementation
//! and no second proof.
//!
//! The order is the interpreter's (`Core::exec_move_op`, `exec_move`):
//!
//! 1. the address, and for a store the registers it writes are captured, before the compute,
//!    because the compute may write them (`F12 = F8 * F7, R8 = R0` reads the old `R0`);
//! 2. the compute, through the handler of its kind;
//! 3. the access, the broadcast load and the index update, as `xfer` does them.
//!
//! What makes it exact when the pieces can bail. The compute handlers answer `Slow` with the core
//! untouched (the fixed ones when an op would set a sticky bit), and a memory access that is not
//! plain (not SRAM, watched, or on a page of translated code) could fault or hit code after the
//! compute ran. So both are decided before anything is written: the access is checked first
//! (`xfer::plain`), the compute answers `Slow` untouched, and either way the handler returns
//! `Slow` having changed nothing and `Core::step` runs the whole instruction. After the compute
//! has run, nothing can bail.
//!
//! VERIFIED: a fused uop equals one `Core::step` (every field `exact_diff` compares, the watch logs
//! included) on random full states in scalar and PEy mode, for every compute the families take:
//! `every_fused_kind_equals_the_interpreter_with_every_compute_family` (3000 cases) and, with a
//! successor uop so the exception path runs, `an_arithmetic_exception_in_the_compute_hands_over_with_a_jump_to_the_next_uop`
//! (4000 cases), max err 0; a mutant that captures after the compute fails the first test.
//!
//! An arithmetic exception raised by the compute pokes the interrupt controller (`irq.due`):
//! like the float handlers the uop then hands over to the driver with `Jump` to the next uop's pc
//! (`poked`), unless it ends the block or finishes the step itself.
use super::layout::{
    a_ii, a_ureg, fused_compute_a, fused_compute_kind, fused_imm, FUSED_REG_MOVE, FUSED_REG_SWAP,
    FUSED_XFER_BASE, MODES,
};
use super::layout::{CLASS_OTHER, CLASS_R, CLASS_S, DIRECT, POST_IMM, POST_M, PRE_IMM, PRE_M};
use super::xfer::{access, address, capture, plain, update};
use crate::core::uop::exec::mem::Mem;
use crate::core::uop::hot::UopHot;
use crate::core::uop::types::{Exit, Handler, Uop, UopCtx, UF_CB, UF_FIN, UF_LAST, UF_SIMD};
use std::sync::OnceLock;

const OK: u32 = Exit::Ok as u32;
const JUMP: u32 = Exit::Jump as u32;
const SLOW: u32 = Exit::Slow as u32;
const FAULT: u32 = Exit::Fault as u32;

/// The compute handlers a fused uop calls: a copy of the table every engine starts from. Registration
/// is static, so the entry of a kind is the same function in the table of a running engine. Built
/// by [`publish`] when an engine's table is built (`UopHot::handler_table`), never by a handler:
/// building it allocates, and a handler must not.
static TABLE: OnceLock<Box<[Handler]>> = OnceLock::new();

/// Keeps a copy of the engine's handler table for the fused uops (the first table built wins; they
/// are all the same).
pub(crate) fn publish(t: &[Handler]) {
    TABLE.get_or_init(|| t.into());
}

/// The published table, empty before the first engine table was built (a fused uop cannot run
/// then, and would answer `Slow`).
#[inline(always)]
fn table() -> &'static [Handler] {
    TABLE.get().map_or(&[], |t| t)
}

/// Runs the compute of the fused uop `up`. `Err(Slow)` when the compute handler asked for the
/// interpreter (it left the core untouched), which the caller returns as it is.
///
/// # Safety
/// The handler ABI: `ctx` is live, `up` points into the uop slice of the running block.
#[inline(always)]
unsafe fn compute(ctx: *mut UopCtx, up: *const Uop) -> Result<(), u32> {
    let u = &*up;
    let kind = fused_compute_kind(u.a);
    let Some(h) = table().get(usize::from(kind)) else {
        return Err(SLOW);
    };
    // `UF_LAST`: the compute handler must not read the uop after this one (it is not ours)
    let tmp = Uop {
        h: kind,
        steps: 1,
        flags: u.flags & UF_SIMD | UF_LAST,
        a: fused_compute_a(u.b),
        b: 31,
        pc: u.pc,
    };
    if h(ctx, &tmp) > JUMP {
        return Err(SLOW);
    }
    Ok(())
}

/// The exit of a fused uop that has run: `Ok`, or `Jump` to the pc of the uop after it when the
/// compute moved `irq.due` (see the module doc). The latch of a circular-buffer wrap the dispatch
/// loop owes a `UF_CB` uop runs here, because a `Jump` skips it.
///
/// # Safety
/// As [`compute`]; the next uop is read only when `up` is neither `UF_LAST` nor `UF_FIN`.
#[inline(always)]
unsafe fn exit(ctx: *mut UopCtx, up: *const Uop, due: u64) -> u32 {
    let (u, ctx) = (&*up, &mut *ctx);
    let core = &mut *ctx.core;
    if core.irq.due == due || u.flags & (UF_LAST | UF_FIN) != 0 {
        return OK;
    }
    if u.flags & UF_CB != 0 && core.cb_wrap.get() != 0 {
        core.latch_cb_overflow();
    }
    ctx.next_pc = (*up.add(1)).pc;
    JUMP
}

/// The transfer with a compute: `xfer` with the compute between the capture and the access.
///
/// # Safety
/// The handler ABI.
#[inline(always)]
unsafe fn xfer_c<const W: bool, const A: u8, const D: u8>(ctx: *mut UopCtx, up: *const Uop) -> u32 {
    let u = &*up;
    let (a, simd) = (u.a, u.flags & UF_SIMD != 0);
    let (ii, ureg, imm) = (a_ii(a), a_ureg(a), fused_imm(u.b));
    let (addr, cap, due) = {
        let m = Mem::new(ctx, up);
        let addr = address::<A>(m.core, a, imm);
        if !plain::<W, D>(&m, addr, simd) {
            return SLOW;
        }
        let cap = if W {
            capture::<D>(m.core, ureg)
        } else {
            (0, 0)
        };
        (addr, cap, m.core.irq.due)
    };
    if let Err(e) = compute(ctx, up) {
        return e;
    }
    let mut m = Mem::new(ctx, up);
    let next = if A <= POST_IMM {
        update::<A>(m.core, a, imm)
    } else {
        0
    };
    if access::<W, D>(&mut m, addr, ureg, simd, cap).is_err() {
        return FAULT;
    }
    if !W && A != DIRECT && D != CLASS_OTHER && (ii == 1 || ii == 9) {
        m.core.broadcast_load(ii, ureg, false);
    }
    if A <= POST_IMM {
        m.core.i[ii] = next;
    }
    let r = m.finish(W);
    if r != OK {
        return r;
    }
    exit(ctx, up, due)
}

/// `Ureg = Ureg` with a compute: the source is captured before the compute (the compute sees and
/// may write the old registers).
unsafe extern "C" fn reg_move_c(ctx: *mut UopCtx, up: *const Uop) -> u32 {
    let a = (*up).a;
    let (src, dst) = ((a & 0x7F) as u8, (a >> 8 & 0x7F) as u8);
    let (cap, due) = {
        let core = &mut *(*ctx).core;
        (core.capture_move(src), core.irq.due)
    };
    if let Err(e) = compute(ctx, up) {
        return e;
    }
    (*(*ctx).core).apply_move_if(dst, src, &cap, true, true);
    exit(ctx, up, due)
}

/// `Rr <-> Ss` with a compute: the compute first, then the swap of what the registers hold now.
unsafe extern "C" fn reg_swap_c(ctx: *mut UopCtx, up: *const Uop) -> u32 {
    let a = (*up).a;
    let due = (*(*ctx).core).irq.due;
    if let Err(e) = compute(ctx, up) {
        return e;
    }
    (*(*ctx).core).swap_regs((a & 15) as usize, (a >> 4 & 15) as usize);
    exit(ctx, up, due)
}

/// The table entry of one fused transfer kind.
unsafe extern "C" fn handler<const W: bool, const A: u8, const D: u8>(
    ctx: *mut UopCtx,
    u: *const Uop,
) -> u32 {
    xfer_c::<W, A, D>(ctx, u)
}

/// Registers one fused transfer kind (the number of the plain kind plus `0x40`).
macro_rules! kind {
    ($t:ident, $w:expr, $a:expr, $d:expr) => {
        $t[usize::from(
            FUSED_XFER_BASE + (($w as u16) * MODES as u16 + $a as u16) * 3 + $d as u16,
        )] = handler::<{ $w }, { $a }, { $d }>;
    };
}

macro_rules! row {
    ($t:ident, $w:expr, $a:expr) => {
        kind!($t, $w, $a, CLASS_R);
        kind!($t, $w, $a, CLASS_S);
        kind!($t, $w, $a, CLASS_OTHER);
    };
}

/// Fills the fused kinds of `t`: the ones an instruction can make. A compute field exists in
/// type 3a (post- and pre-modify with a modify register, any register class) and type 4a (an
/// immediate offset, `R0..R15` only: its register field has 4 bits); the direct and the other
/// immediate forms (types 14 and 15) have none.
pub(super) fn register(t: &mut [Handler]) {
    row!(t, false, POST_M);
    kind!(t, false, POST_IMM, CLASS_R);
    row!(t, false, PRE_M);
    kind!(t, false, PRE_IMM, CLASS_R);
    row!(t, true, POST_M);
    kind!(t, true, POST_IMM, CLASS_R);
    row!(t, true, PRE_M);
    kind!(t, true, PRE_IMM, CLASS_R);
    t[usize::from(FUSED_REG_MOVE.0)] = reg_move_c;
    t[usize::from(FUSED_REG_SWAP.0)] = reg_swap_c;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::types::bail_handler;

    #[test]
    fn registration_fills_the_reachable_fused_kinds_only() {
        let marker: Handler = bail_handler;
        let mut t = vec![marker; 0x500];
        register(&mut t);
        let changed: Vec<usize> = (0..t.len())
            .filter(|&i| t[i] as usize != marker as usize)
            .collect();
        // (3 + 1 + 3 + 1) kinds per direction, the move and the swap
        assert_eq!(changed.len(), 16 + 2, "{changed:x?}");
        assert!(changed.iter().all(|i| (0x340..0x362).contains(i)));
        assert!(changed.contains(&0x360) && changed.contains(&0x361));
    }
}
