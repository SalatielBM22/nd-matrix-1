//! Conditional transfers without a compute (types 3a/3b/4a/4b with `IF cond`): the transfer of
//! `xfer` behind the condition of the instruction, evaluated per element like the interpreter does.
//!
//! OWNER: W2-DRIVE (perf round 2). On ORG Core2 a conditional move was 4% of the steps of a pass
//! and stayed an `Interp` uop (the move family took the unconditional forms only).
//!
//! What the interpreter does (`Core::exec_move_op` / `exec_move`, `mem_transfer_with`):
//!
//! 1. `cond_ok` is the condition on PEx's flags, `cond_y` on PEy's, which counts only in SIMD mode
//!    (`UF_SIMD`, baked into the block). When neither holds the instruction does nothing at all:
//!    no address, no index update, no wrap noted, no broadcast;
//! 2. otherwise the address, the update of the index and the capture are those of the plain
//!    transfer, and the index is updated whichever element's condition held;
//! 3. a store writes `addr` when `cond_ok` and, in SIMD mode, `addr + 1` when `cond_y`;
//! 4. a load of a data register (R or S) writes the register when `cond_ok` and, in SIMD mode, its
//!    twin from `addr + 1` when `cond_y`; a register that is not a data register has no twin, so in
//!    SIMD mode it loads when either element's condition holds (VERIFIED in the interpreter by the
//!    census cases it cites: `IF cc M12 = DM(I0, M0)` over 10 conditions and SIMD states);
//! 5. the broadcast load of `I1` / `I9` runs whenever the instruction did.
//!
//! VERIFIED: equal to one `Core::step` (every field `exact_diff` compares) on random full states in
//! scalar and PEy mode with random flags on both elements, 4000 cases over the 16 reachable kinds,
//! max err 0: `every_conditional_kind_equals_the_interpreter_on_random_states`; a mutant that gates
//! the PEy twin with the wrong element's condition fails it.
//!
//! Operand `b` holds the condition code (bits 0..4) and the signed immediate of type 4 (bits 26..31,
//! `layout::cond_operand`); `a` is the plain transfer's. The kinds are the plain kinds plus `0x80`.
use super::layout::{
    a_ii, a_ureg, cond_code, fused_imm, CLASS_OTHER, CLASS_R, CLASS_S, COND_XFER_BASE, MODES,
    POST_IMM, POST_M, PRE_IMM, PRE_M,
};
use super::xfer::{address, capture, plain, put, put_twin, update};
use crate::core::uop::exec::mem::{Bad, Mem};
use crate::core::uop::types::{Exit, Handler, Uop, UopCtx, UF_SIMD};

const OK: u32 = Exit::Ok as u32;
const SLOW: u32 = Exit::Slow as u32;
const FAULT: u32 = Exit::Fault as u32;

/// The accesses of `mem_transfer_with` behind the per-element conditions (steps 3 and 4).
#[inline(always)]
fn access<const W: bool, const D: u8>(
    m: &mut Mem<'_>,
    addr: u32,
    ureg: u8,
    simd: bool,
    (x_ok, y_ok): (bool, bool),
    cap: (u32, u32),
) -> Result<(), Bad> {
    if W {
        if x_ok {
            m.wr(addr, cap.0)?;
        }
        if simd && y_ok {
            m.wr(addr.wrapping_add(1), cap.1)?;
        }
    } else {
        let data = D != CLASS_OTHER;
        if x_ok || (simd && !data && y_ok) {
            let v = m.rd(addr)?;
            put::<D>(m.core, ureg, v);
        }
        if simd && data && y_ok {
            let v = m.rd(addr.wrapping_add(1))?;
            put_twin::<D>(m.core, ureg, v);
        }
    }
    Ok(())
}

/// The conditional transfer uop.
///
/// # Safety
/// The handler ABI: `ctx` and `u` are valid and `ctx.core` is the live core.
#[inline(always)]
unsafe fn xfer_cond<const W: bool, const A: u8, const D: u8>(
    ctx: *mut UopCtx,
    u: *const Uop,
) -> u32 {
    let mut m = Mem::new(ctx, u);
    let (a, b) = (m.u.a, m.u.b);
    let simd = m.u.flags & UF_SIMD != 0;
    let (ii, ureg, imm) = (a_ii(a), a_ureg(a), fused_imm(b));
    let c = cond_code(b);
    let ok = (m.core.cond_for(false, c), simd && m.core.cond_for(true, c));
    if !(ok.0 || ok.1) {
        return OK;
    }
    let addr = address::<A>(m.core, a, imm);
    if m.fin() && !plain::<W, D>(&m, addr, simd) {
        return SLOW;
    }
    let next = if A <= POST_IMM {
        update::<A>(m.core, a, imm)
    } else {
        0
    };
    let cap = if W {
        capture::<D>(m.core, ureg)
    } else {
        (0, 0)
    };
    if access::<W, D>(&mut m, addr, ureg, simd, ok, cap).is_err() {
        return FAULT;
    }
    if !W && D != CLASS_OTHER && (ii == 1 || ii == 9) {
        m.core.broadcast_load(ii, ureg, false);
    }
    if A <= POST_IMM {
        m.core.i[ii] = next;
    }
    m.finish(W)
}

/// The table entry of one conditional transfer kind.
unsafe extern "C" fn handler<const W: bool, const A: u8, const D: u8>(
    ctx: *mut UopCtx,
    u: *const Uop,
) -> u32 {
    xfer_cond::<W, A, D>(ctx, u)
}

macro_rules! kind {
    ($t:ident, $w:expr, $a:expr, $d:expr) => {
        $t[usize::from(
            COND_XFER_BASE + (($w as u16) * MODES as u16 + $a as u16) * 3 + $d as u16,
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

/// Fills the conditional transfer kinds of `t`: the ones an instruction can make. `IF cond`
/// exists in types 3 (modify register, any class) and 4 (immediate, `R0..R15`).
pub(super) fn register(t: &mut [Handler]) {
    row!(t, false, POST_M);
    kind!(t, false, POST_IMM, CLASS_R);
    row!(t, false, PRE_M);
    kind!(t, false, PRE_IMM, CLASS_R);
    row!(t, true, POST_M);
    kind!(t, true, POST_IMM, CLASS_R);
    row!(t, true, PRE_M);
    kind!(t, true, PRE_IMM, CLASS_R);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::types::bail_handler;

    #[test]
    fn registration_fills_the_reachable_conditional_kinds_only() {
        let marker: Handler = bail_handler;
        let mut t = vec![marker; 0x500];
        register(&mut t);
        let changed: Vec<usize> = (0..t.len())
            .filter(|&i| t[i] as usize != marker as usize)
            .collect();
        assert_eq!(changed.len(), 16, "{changed:x?}");
        assert!(changed.iter().all(|i| (0x380..0x39E).contains(i)));
    }
}
