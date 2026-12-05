//! Which move instructions become a fast uop, and which kind, operands and flags each gets.
//!
//! OWNER: W2-MOVE. The decision follows the table of `exec/h_move/layout.rs`:
//!
//! | instruction | uop |
//! |---|---|
//! | `DM/PM` load or store, types 3a/3b/3c, 4a/4b, 14a, 15a/15b | a transfer kind: (write, address mode, register class) |
//! | `Un = <imm>`, type 17a/17b | `LOAD_IMM` + class |
//! | `DM/PM(Ii, Mm) = <imm>`, type 16a/16b | `IMM_STORE` |
//! | `MODIFY(Is, Mm)`, type 7a/7b | `MODIFY` |
//! | `MODIFY` / `BITREV(Is, <imm>)`, type 19a | `MODIFY_IMM`, `BITREV_IMM` |
//! | `Ureg = Ureg`, `Rr <-> Ss`, type 5a/5b | `REG_MOVE`, `REG_SWAP` |
//! | dual data move, type 1a/1b | `DUAL` |
//!
//! Taken only when the handler can reproduce the interpreter exactly: unconditional (`IF TRUE`,
//! cond 31), no long-word access, VISA code, and registers below the system registers
//! (`SYS_UREG`: their reads and writes depend on `pc`, the step count and the interrupt state, and
//! a write can change what a block assumes).
//!
//! A transfer, register move or swap with a compute in parallel (types 3a, 4a, 5a) becomes ONE
//! fused uop (`exec/h_move/fused.rs`) when the compute families take the compute as an
//! instruction of its own: the uop carries the compute's kind and operand and its handler runs
//! them next to the move. The compute is lowered by `FloatFamily` and `FixedFamily` into a scratch
//! block, so what runs is the handler their own differential tests prove; a compute neither takes
//! stays with the interpreter, and so does a fused form outside a block's delay slot protocol
//! (the first slot of a delayed branch, as for the float family).
//!
//! Flags: `UF_SIMD` on every uop of a PEy block, `UF_CB` exactly on the uops that can wrap the
//! circular buffer of `I7` or `I15` (a post-modify, `MODIFY` or dual move through that index), so
//! the dispatcher latches `CB7I` / `CB15I` after them and the translator ends the block there.
//! The instruction length goes to the top bits of operand `a` (`mem::LEN_SHIFT`): a handler that
//! leaves the block early needs the pc after the instruction.
use crate::core::aot_mem::{Addr, Data, MemXfer};
use crate::core::decode_cache::{CachedInsn, ComputeOp, DecodedOp, DualMoveOp, MoveOp};
use crate::core::uop::exec::h_move::layout::{
    class_of, cond_operand, conditional_of, dual_a, fuse_operands, fused_of, load_imm_kind, pair_a,
    xfer_a, xfer_kind, Side, BITREV_IMM, CLASS_R, DIRECT, DUAL, IMM_STORE, MODIFY, MODIFY_IMM,
    POST_IMM, POST_M, PRE_IMM, PRE_M, REG_MOVE, REG_SWAP,
};
use crate::core::uop::lower::builder::BlockBuilder;
use crate::core::uop::lower::fixed::FixedFamily;
use crate::core::uop::lower::float::FloatFamily;
use crate::core::uop::lower::{Family, LowerCtx};
use crate::core::uop::types::{Uop, UopKind, UF_CB, UF_SIMD};
use crate::core::Core;
use crate::visa::{bits, Kind};

/// Index registers whose circular-buffer wrap raises an interrupt (`CB7I`, `CB15I`).
const fn wraps_interrupt(ii: u8) -> bool {
    ii == 7 || ii == 15
}

/// Whether the instruction has no compute in parallel: the kinds with a compute field need it to
/// be 0 (`ComputeOp::Nop`), the other kinds have none.
fn compute_free(kind: Kind, w: u64) -> bool {
    !matches!(
        kind,
        Kind::T1a | Kind::T3a | Kind::T4a | Kind::T5a | Kind::T7a
    ) || bits(w, 22, 0) == 0
}

/// The uop of `c`, `None` when the instruction stays with the interpreter. `out` is the block under
/// construction (a fused form depends on the delay slots it owes).
pub(super) fn lowered(cx: &LowerCtx<'_>, c: &CachedInsn, out: &BlockBuilder) -> Option<Uop> {
    if c.isa || cx.isa {
        return None;
    }
    let len = c
        .next_pc
        .checked_sub(c.pc)
        .filter(|n| (1..=3).contains(n))?;
    let Some((kind, a, b, cb)) = shape(c, len) else {
        let (kind, a, b, cb) = conditional(c, len)?;
        return Some(uop_of(cx, c, (kind, a, b), cb));
    };
    let (kind, a, b) = if compute_free(c.insn.kind, c.w) {
        (kind, a, b)
    } else {
        fuse(cx, c, out, (kind, a, b))?
    };
    Some(uop_of(cx, c, (kind, a, b), cb))
}

/// The uop of a lowered move: one step at `c.pc`, flagged for PEy and for a circular-buffer wrap.
fn uop_of(cx: &LowerCtx<'_>, c: &CachedInsn, (kind, a, b): (UopKind, u32, u32), cb: bool) -> Uop {
    let mut u = Uop::new(kind, 1, c.pc, a, b);
    if cx.simd {
        u.flags |= UF_SIMD;
    }
    if cb {
        u.flags |= UF_CB;
    }
    u
}

/// `(kind, a, b, can wrap I7/I15)` of a conditional transfer (`IF cond`, types 3 and 4, no
/// compute): the plain transfer of the same word with the condition TRUE, as its conditional twin
/// (`exec/h_move/cond.rs`) with the condition code in `b`.
fn conditional(c: &CachedInsn, len: u32) -> Option<(UopKind, u32, u32, bool)> {
    let kind = c.insn.kind;
    if !matches!(kind, Kind::T3a | Kind::T3b | Kind::T4a | Kind::T4b)
        || !compute_free(kind, c.w)
        || c.cond >= 31
    {
        return None;
    }
    let x = MemXfer::from_insn(&c.insn, c.w | 31 << 33)?;
    let (plain, a, b, cb) = transfer(&x, len)?;
    Some((conditional_of(plain)?, a, cond_operand(b, c.cond)?, cb))
}

/// The fused uop of a move `(kind, a, b)` that has a compute in parallel: the kind of its fused
/// twin and the operands carrying the compute, `None` when it stays with the interpreter (a form
/// without a fused twin, a compute the families do not take, operands that do not fit, the first
/// delay slot).
fn fuse(
    cx: &LowerCtx<'_>,
    c: &CachedInsn,
    out: &BlockBuilder,
    (kind, a, b): (UopKind, u32, u32),
) -> Option<(UopKind, u32, u32)> {
    // as the float family: a compute that raises an exception hands over to the driver, which a
    // `finish_step` still owed after the first slot of a delayed branch would not allow
    if out.owed_slots() > 1 {
        return None;
    }
    let fused = fused_of(kind)?;
    let op = ComputeOp::decode(bits(c.w, 22, 0));
    if matches!(op, ComputeOp::Nop | ComputeOp::Invalid) {
        return None;
    }
    // the compute as the instruction of its own the families lower (condition TRUE)
    let alone = CachedInsn {
        op: DecodedOp::ComputeBoth { op },
        ..*c
    };
    let mut scratch = BlockBuilder::new(c.pc, cx.simd, false);
    let taken = FloatFamily::lower(cx, &alone, &mut scratch)
        || FixedFamily::lower(cx, &alone, &mut scratch);
    let [u] = scratch.uops() else { return None };
    if !taken || u.steps != 1 || u.b != 31 || u.flags & !UF_SIMD != 0 {
        return None;
    }
    let (fa, fb) = fuse_operands(a, b, UopKind(u.h), u.a)?;
    Some((fused, fa, fb))
}

/// `(kind, a, b, can wrap I7/I15)` of the instruction.
fn shape(c: &CachedInsn, len: u32) -> Option<(UopKind, u32, u32, bool)> {
    match c.op {
        DecodedOp::ModifyImm => return modify_imm(c.w, len),
        DecodedOp::DualMove(dm) => return dual(dm, len),
        DecodedOp::Move(MoveOp::RegMove {
            src, dst, cond: 31, ..
        }) => {
            class_of(src)?;
            class_of(dst)?;
            return Some((REG_MOVE, pair_a(src, dst, 8, len), 0, false));
        }
        DecodedOp::Move(MoveOp::RegSwap { r, s, cond: 31, .. }) => {
            return Some((REG_SWAP, pair_a(r, s, 4, len), 0, false));
        }
        DecodedOp::Move(MoveOp::LoadImm { ureg, value }) => {
            let kind = load_imm_kind(class_of(ureg)?);
            return Some((kind, xfer_a(0, 0, ureg, len), value, false));
        }
        _ => {}
    }
    transfer(&MemXfer::from_insn(&c.insn, c.w)?, len)
}

/// The uop of a decoded memory transfer or index modify.
fn transfer(x: &MemXfer, len: u32) -> Option<(UopKind, u32, u32, bool)> {
    let ii = x.ii;
    let (mode, mi, imm) = match x.addr {
        Addr::PostM(m) => (POST_M, m, 0),
        Addr::PostImm(d) => (POST_IMM, 0, d),
        Addr::PreM(m) => (PRE_M, m, 0),
        Addr::PreImm(d) => (PRE_IMM, 0, d),
        Addr::Direct(a) => (DIRECT, 0, a),
        Addr::None => return None,
    };
    let post = mode == POST_M || mode == POST_IMM;
    match x.data {
        Data::Reg { ureg, write } => {
            let class = class_of(ureg)?;
            // type 4 has a 4-bit register field: no such instruction, and no handler either
            if mode == POST_IMM && class != CLASS_R {
                return None;
            }
            let kind = xfer_kind(write, mode, class);
            Some((
                kind,
                xfer_a(ii, mi, ureg, len),
                imm,
                post && wraps_interrupt(ii),
            ))
        }
        Data::Imm(v) => Some((IMM_STORE, xfer_a(ii, mi, 0, len), v, wraps_interrupt(ii))),
        Data::Modify { dst, src } => {
            // a SHARC+ core flags the destination (`Core::modify_to`), so either may latch
            let cb = wraps_interrupt(src) || wraps_interrupt(dst);
            Some((MODIFY, xfer_a(src, dst, mi, len), 0, cb))
        }
        _ => None,
    }
}

/// Type 19a, fields as `Core::exec_modify_imm` reads them.
fn modify_imm(w: u64, len: u32) -> Option<(UopKind, u32, u32, bool)> {
    let bank = Core::dag_bank(bits(w, 38, 38)) as u8;
    let src = bits(w, 34, 32) as u8 + bank;
    let dst = (bits(w, 37, 35) ^ bits(w, 34, 32)) as u8 + bank;
    let a = xfer_a(src, dst, 0, len);
    let data = bits(w, 31, 0) as u32;
    if bits(w, 39, 39) == 1 {
        Some((BITREV_IMM, a, data, false))
    } else {
        Some((
            MODIFY_IMM,
            a,
            data,
            wraps_interrupt(src) || wraps_interrupt(dst),
        ))
    }
}

/// Types 1a / 1b (the compute was checked to be absent).
fn dual(d: DualMoveOp, len: u32) -> Option<(UopKind, u32, u32, bool)> {
    let side = |i, m, reg, write| Side { i, m, reg, write };
    let dm = side(d.dmi, d.dmm, d.dm_reg, d.dm_write);
    let pm = side(d.pmi, d.pmm, d.pm_reg, d.pm_write);
    Some((
        DUAL,
        dual_a(dm, pm, len),
        0,
        wraps_interrupt(d.dmi) || wraps_interrupt(d.pmi),
    ))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod basic_tests {
    use super::*;
    use crate::core::support::core_with;
    use crate::core::uop::config::UopConfig;
    use crate::core::uop::lower::decode::decode_at;

    /// Whether `lowered` takes the first instruction of `program` (the cases are in `tests.rs`).
    fn taken(program: &[u16]) -> bool {
        let mut core = core_with(program);
        let pc = core.pc;
        let insn = decode_at(&mut core, pc);
        let cfg = UopConfig::default();
        let cx = LowerCtx {
            cfg: &cfg,
            stop_pc: None,
            simd: false,
            isa: false,
        };
        lowered(&cx, &insn, &BlockBuilder::new(pc, false, false)).is_some()
    }

    #[test]
    fn a_dag_load_is_a_move_and_a_nop_or_a_compute_is_not() {
        let load = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4);
        assert!(taken(&[load]));
        assert!(!taken(&[0x0001]), "NOP");
        assert!(!taken(&[0x013e, 0x0000, 0x1312]), "an ALU compute");
    }
}
