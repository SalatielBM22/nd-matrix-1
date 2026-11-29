//! Kind numbers and operand layout of the move range `0x300..0x400`, shared by the lowering
//! (`lower/moves`, which writes them) and the handlers (which read them).
//!
//! OWNER: W2-MOVE. Operand `a` always carries the instruction length in its top two bits
//! (`mem::LEN_SHIFT`), the rest depends on the kind:
//!
//! | kind | `a` (low bits first) | `b` |
//! |---|---|---|
//! | `XFER` family (26 of 30 numbers) | `ii` 4, `mi` 4, `ureg` 7 | offset, delta or absolute address |
//! | `LOAD_IMM`, +class | `ureg` 7 | the value |
//! | `IMM_STORE` | `ii` 4, `mi` 4 | the value |
//! | `MODIFY` | `src` 4, `dst` 4, `mi` 4 | 0 |
//! | `MODIFY_IMM`, `BITREV_IMM` | `src` 4, `dst` 4 | the data |
//! | `REG_MOVE` | `src` 7, `dst` 7 | 0 |
//! | `REG_SWAP` | `r` 4, `s` 4 | 0 |
//! | `DUAL` | DM: `i` 3, `m` 3, reg 4, write 1; PM: the same (`i` and `m` without the +8), 22 bits | 0 |
//!
//! `XFER` kinds are `MOVE_BASE + (write * 5 + mode) * 3 + class`: 30 numbers, one body, 26
//! handlers (type 4, the only post-modify with an immediate, has a 4-bit register field, so its
//! `S` and other-register numbers are never made).
use super::super::mem::LEN_SHIFT;
use crate::core::uop::types::UopKind;

/// Address mode: access at `Ii`, then `Ii = modified(Ii, Mm)` (circular when enabled).
pub(crate) const POST_M: u8 = 0;
/// Access at `Ii`, then `Ii = modified_by(Ii, imm)` (type 4 with the U bit).
pub(crate) const POST_IMM: u8 = 1;
/// Access at `Ii + Mm`, no update, no wrap.
pub(crate) const PRE_M: u8 = 2;
/// Access at `Ii + imm`, no update.
pub(crate) const PRE_IMM: u8 = 3;
/// Access at the absolute address `imm` (type 14a).
pub(crate) const DIRECT: u8 = 4;
/// Number of address modes.
pub(crate) const MODES: u8 = 5;

/// Register class: a data register of PEx (`R0..R15`, code `0x00..=0x0F`), its PEy twin is `S`.
pub(crate) const CLASS_R: u8 = 0;
/// A data register of PEy (`S0..S15`, code `0x50..=0x5F`), its twin is `R`.
pub(crate) const CLASS_S: u8 = 1;
/// Any other universal register below the system registers (`I`, `M`, `L`, `B`): no twin.
pub(crate) const CLASS_OTHER: u8 = 2;

/// First universal register code of the system registers, which the move uops leave to the
/// interpreter (their reads and writes depend on `pc`, `steps` and the interrupt state).
/// VERIFIED: the same constant as `lower::cut::SYS_UREG` (the bound the translator cuts blocks
/// at), checked by `classes_split_the_register_file`, which compares the two values and the
/// class of every register code below and above the bound, max err 0.
pub(crate) const SYS_UREG: u8 = 0x60;

/// The register class of `ureg`, `None` for a system register.
pub(crate) const fn class_of(ureg: u8) -> Option<u8> {
    match ureg {
        0x00..=0x0F => Some(CLASS_R),
        0x50..=0x5F => Some(CLASS_S),
        0x10..SYS_UREG => Some(CLASS_OTHER),
        _ => None,
    }
}

/// The kind of the transfer handler for a load or store (`write`), `mode` and register `class`.
pub(crate) const fn xfer_kind(write: bool, mode: u8, class: u8) -> UopKind {
    UopKind(UopKind::MOVE_BASE + (write as u16 * MODES as u16 + mode as u16) * 3 + class as u16)
}

/// `Un = <imm>`, plus the register class (3 kinds).
pub(crate) const LOAD_IMM: u16 = UopKind::MOVE_BASE + 0x20;
/// `DM/PM(Ii, Mm) = <imm>`, post-modify.
pub(crate) const IMM_STORE: UopKind = UopKind(UopKind::MOVE_BASE + 0x24);
/// `Id = MODIFY(Is, Mm)`.
pub(crate) const MODIFY: UopKind = UopKind(UopKind::MOVE_BASE + 0x25);
/// `Id = MODIFY(Is, <imm>)`.
pub(crate) const MODIFY_IMM: UopKind = UopKind(UopKind::MOVE_BASE + 0x26);
/// `Id = BITREV(Is, <imm>)`.
pub(crate) const BITREV_IMM: UopKind = UopKind(UopKind::MOVE_BASE + 0x27);
/// `Ureg = Ureg`.
pub(crate) const REG_MOVE: UopKind = UopKind(UopKind::MOVE_BASE + 0x28);
/// `Rr <-> Ss`.
pub(crate) const REG_SWAP: UopKind = UopKind(UopKind::MOVE_BASE + 0x29);
/// Dual data move without compute.
pub(crate) const DUAL: UopKind = UopKind(UopKind::MOVE_BASE + 0x2A);

/// First of the 30 numbers of the transfers with a compute in parallel (`fused.rs`): kind
/// `FUSED_XFER_BASE + (write * MODES + mode) * 3 + class`, the number of [`xfer_kind`] plus
/// `0x40`. ASSUMED: like every kind number it is a partition of the handler table, not a hardware
/// fact; the layout of the range is pinned by `every_plain_transfer_has_one_fused_twin_and_nothing_else_has`.
pub(crate) const FUSED_XFER_BASE: u16 = UopKind::MOVE_BASE + 0x40;
/// `Ureg = Ureg` with a compute in parallel.
pub(crate) const FUSED_REG_MOVE: UopKind = UopKind(UopKind::MOVE_BASE + 0x60);
/// `Rr <-> Ss` with a compute in parallel.
pub(crate) const FUSED_REG_SWAP: UopKind = UopKind(UopKind::MOVE_BASE + 0x61);
/// Offset between a plain transfer kind and its fused twin.
const FUSED_XFER_OFFSET: u16 = FUSED_XFER_BASE - UopKind::MOVE_BASE;

/// The fused twin of a plain move kind: a transfer, the register move or the swap. `None` for
/// every other kind (they have no compute in parallel).
pub(crate) const fn fused_of(kind: UopKind) -> Option<UopKind> {
    match kind.0 {
        k if k >= UopKind::MOVE_BASE && k < UopKind::MOVE_BASE + 30 => {
            Some(UopKind(k + FUSED_XFER_OFFSET))
        }
        k if k == REG_MOVE.0 => Some(FUSED_REG_MOVE),
        k if k == REG_SWAP.0 => Some(FUSED_REG_SWAP),
        _ => None,
    }
}

/// Bit position of the compute's handler kind in operand `a` of a fused uop (above the 15 bits of
/// the move fields, below the instruction length). ASSUMED: the bit positions of this block are
/// this file's own layout, pinned by
/// `a_fused_uop_keeps_the_move_fields_the_compute_kind_operand_and_immediate`.
pub(crate) const FUSE_KIND_SHIFT: u32 = 15;
/// Width mask of the compute kind (`UopKind::MAX` is `0x500`, 11 bits).
const FUSE_KIND_MASK: u32 = 0x7FF;
/// Bits of operand `b` of a fused uop that hold the operand `a` of the compute uop.
const FUSE_B_BITS: u32 = 24;
/// Bit position of the signed 6-bit immediate of a fused transfer in operand `b` (type 4).
const FUSE_IMM_SHIFT: u32 = 26;

/// Operands `(a, b)` of a fused uop from those of the plain move uop (`a`, `b`) and of the compute
/// uop it runs (`kind`, `ca`), `None` when they do not fit: the compute kind needs 11 bits and its
/// operand 24, the move's `b` must be a 6-bit signed immediate (type 4) or 0.
pub(crate) fn fuse_operands(a: u32, b: u32, kind: UopKind, ca: u32) -> Option<(u32, u32)> {
    let imm_fits = ((b as i32) << FUSE_IMM_SHIFT >> FUSE_IMM_SHIFT) as u32 == b;
    let free = a >> FUSE_KIND_SHIFT & FUSE_KIND_MASK == 0;
    (u32::from(kind.0) <= FUSE_KIND_MASK && ca >> FUSE_B_BITS == 0 && imm_fits && free).then_some((
        a | u32::from(kind.0) << FUSE_KIND_SHIFT,
        ca | b << FUSE_IMM_SHIFT,
    ))
}

/// The handler kind of the compute of a fused uop.
#[inline(always)]
pub(crate) const fn fused_compute_kind(a: u32) -> u16 {
    (a >> FUSE_KIND_SHIFT & FUSE_KIND_MASK) as u16
}

/// Operand `a` of the compute uop of a fused uop.
#[inline(always)]
pub(crate) const fn fused_compute_a(b: u32) -> u32 {
    b & ((1 << FUSE_B_BITS) - 1)
}

/// The signed immediate of a fused transfer (the `b` of its plain twin).
#[inline(always)]
pub(crate) const fn fused_imm(b: u32) -> u32 {
    ((b as i32) >> FUSE_IMM_SHIFT) as u32
}

/// First of the 30 numbers of the conditional transfers (`cond.rs`): kind `COND_XFER_BASE + (write
/// * MODES + mode) * 3 + class`, the number of [`xfer_kind`] plus `0x80`. ASSUMED: a partition of
/// the handler table (see [`FUSED_XFER_BASE`]), pinned by
/// `a_conditional_transfer_keeps_the_condition_and_the_immediate`.
pub(crate) const COND_XFER_BASE: u16 = UopKind::MOVE_BASE + 0x80;

/// The conditional twin of a plain transfer kind, `None` for every other kind.
pub(crate) const fn conditional_of(kind: UopKind) -> Option<UopKind> {
    match kind.0 {
        k if k >= UopKind::MOVE_BASE && k < UopKind::MOVE_BASE + 30 => {
            Some(UopKind(k + COND_XFER_BASE - UopKind::MOVE_BASE))
        }
        _ => None,
    }
}

/// Operand `b` of a conditional transfer from that of its plain twin (`b`: 0 or a 6-bit signed
/// immediate) and the condition code (`0..31`): the condition in bits 0..4, the immediate in
/// bits 26..31 (as in a fused uop). `None` when the immediate does not fit.
pub(crate) fn cond_operand(b: u32, cond: u8) -> Option<u32> {
    let fits = ((b as i32) << FUSE_IMM_SHIFT >> FUSE_IMM_SHIFT) as u32 == b;
    (fits && cond < 32).then_some(u32::from(cond) | b << FUSE_IMM_SHIFT)
}

/// The condition code of a conditional transfer.
#[inline(always)]
pub(crate) const fn cond_code(b: u32) -> u64 {
    (b & 31) as u64
}

/// The kind of `LOAD_IMM` for register class `class`.
pub(crate) const fn load_imm_kind(class: u8) -> UopKind {
    UopKind(LOAD_IMM + class as u16)
}

/// `a` of a transfer or an immediate store.
pub(crate) const fn xfer_a(ii: u8, mi: u8, ureg: u8, len: u32) -> u32 {
    ii as u32 | (mi as u32) << 4 | (ureg as u32) << 8 | len << LEN_SHIFT
}

/// `a` of the two-register kinds: low register, high register at bit `shift`.
pub(crate) const fn pair_a(lo: u8, hi: u8, shift: u32, len: u32) -> u32 {
    lo as u32 | (hi as u32) << shift | len << LEN_SHIFT
}

/// Index register field of `a`.
#[inline(always)]
pub(crate) const fn a_ii(a: u32) -> usize {
    (a & 15) as usize
}

/// Modify register field of `a`.
#[inline(always)]
pub(crate) const fn a_mi(a: u32) -> usize {
    (a >> 4 & 15) as usize
}

/// Universal register field of `a`.
#[inline(always)]
pub(crate) const fn a_ureg(a: u32) -> u8 {
    (a >> 8 & 0x7F) as u8
}

/// One side (DM or PM) of a dual move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Side {
    /// Index register, `0..16` (DM side `0..8`, PM side `8..16`).
    pub i: u8,
    /// Modify register, `0..16` (DM side `0..8`, PM side `8..16`).
    pub m: u8,
    /// Data register `R0..R15`.
    pub reg: u8,
    pub write: bool,
}

/// The 11 bits of one side of a dual move.
const fn side_bits(s: Side) -> u32 {
    (s.i & 7) as u32 | ((s.m & 7) as u32) << 3 | (s.reg as u32) << 6 | (s.write as u32) << 10
}

/// One side from its 11 bits and the DAG bank offset (0 for DM, 8 for PM).
#[inline(always)]
const fn side_of(bits: u32, bank: u8) -> Side {
    Side {
        i: (bits & 7) as u8 + bank,
        m: (bits >> 3 & 7) as u8 + bank,
        reg: (bits >> 6 & 15) as u8,
        write: bits >> 10 & 1 != 0,
    }
}

/// `a` of a dual move.
pub(crate) const fn dual_a(dm: Side, pm: Side, len: u32) -> u32 {
    side_bits(dm) | side_bits(pm) << 11 | len << LEN_SHIFT
}

/// The sides of a dual move from its `a`.
#[inline(always)]
pub(crate) const fn dual_sides(a: u32) -> (Side, Side) {
    (side_of(a, 0), side_of(a >> 11, 8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::types::KindFamily;

    #[test]
    fn classes_split_the_register_file() {
        for code in 0..0x80u8 {
            let want = match code >> 4 {
                0 => Some(CLASS_R),
                5 => Some(CLASS_S),
                1..=4 => Some(CLASS_OTHER),
                _ => None,
            };
            assert_eq!(class_of(code), want, "{code:#x}");
        }
        assert_eq!(SYS_UREG, 0x60);
        assert_eq!(SYS_UREG, crate::core::uop::lower::cut::SYS_UREG);
    }

    #[test]
    fn kinds_are_distinct_and_inside_the_move_range() {
        let mut seen = std::collections::BTreeSet::new();
        for write in [false, true] {
            for mode in 0..MODES {
                for class in 0..3 {
                    assert!(seen.insert(xfer_kind(write, mode, class).0));
                }
            }
        }
        assert_eq!(seen.len(), 30);
        for class in 0..3 {
            assert!(seen.insert(load_imm_kind(class).0));
        }
        for k in [
            IMM_STORE, MODIFY, MODIFY_IMM, BITREV_IMM, REG_MOVE, REG_SWAP, DUAL,
        ] {
            assert!(seen.insert(k.0), "{k:?}");
        }
        for k in &seen {
            assert_eq!(UopKind(*k).family(), Some(KindFamily::Move));
        }
        assert_eq!(xfer_kind(false, POST_M, CLASS_R).0, UopKind::MOVE_BASE);
        assert_eq!(seen.last().copied(), Some(UopKind::MOVE_BASE + 0x2A));
    }

    #[test]
    fn a_fused_uop_keeps_the_move_fields_the_compute_kind_operand_and_immediate() {
        let a = xfer_a(7, 3, 0x5F, 2);
        for imm in [0u32, 1, 31, (-1i32) as u32, (-32i32) as u32] {
            let (fa, fb) = fuse_operands(a, imm, UopKind(0x4FF), 0xAB_CDEF).unwrap();
            assert_eq!(
                (a_ii(fa), a_mi(fa), a_ureg(fa), fa >> LEN_SHIFT),
                (7, 3, 0x5F, 2)
            );
            assert_eq!(fused_compute_kind(fa), 0x4FF);
            assert_eq!((fused_compute_a(fb), fused_imm(fb)), (0xAB_CDEF, imm));
        }
        // what does not fit is refused: a 7-bit immediate, a 25-bit operand, a kind past 11 bits
        assert_eq!(fuse_operands(a, 32, UopKind(0x100), 0), None);
        assert_eq!(fuse_operands(a, 0, UopKind(0x100), 1 << 24), None);
        assert_eq!(fuse_operands(a, 0, UopKind(0x800), 0), None);
        // an operand that already uses the field is refused, not merged
        assert_eq!(fuse_operands(a | 1 << 15, 0, UopKind(0x100), 0), None);
    }

    #[test]
    fn a_conditional_transfer_keeps_the_condition_and_the_immediate() {
        for (imm, cond) in [
            (0u32, 0u8),
            (5, 16),
            ((-3i32) as u32, 31),
            ((-32i32) as u32, 9),
        ] {
            let b = cond_operand(imm, cond).unwrap();
            assert_eq!((cond_code(b), fused_imm(b)), (u64::from(cond), imm));
        }
        assert_eq!(cond_operand(32, 1), None, "a 7-bit immediate");
        assert_eq!(cond_operand(0, 32), None, "no such condition");
        let k = conditional_of(xfer_kind(true, PRE_IMM, CLASS_R)).unwrap();
        assert_eq!(k.0, 0x380 + 24);
        assert_eq!(conditional_of(REG_MOVE), None);
        assert_eq!(UopKind(k.0).family(), Some(KindFamily::Move));
    }

    #[test]
    fn every_plain_transfer_has_one_fused_twin_and_nothing_else_has() {
        let mut twins = std::collections::BTreeSet::new();
        for k in 0..0x100u16 {
            let kind = UopKind(UopKind::MOVE_BASE + k);
            if let Some(f) = fused_of(kind) {
                assert!(twins.insert(f.0), "{k:#x}");
                assert_eq!(UopKind(f.0).family(), Some(KindFamily::Move));
                assert!(f.0 >= UopKind::MOVE_BASE + 0x40);
            }
        }
        assert_eq!(
            twins.len(),
            30 + 2,
            "30 transfer numbers, the move and the swap"
        );
        assert_eq!(
            fused_of(xfer_kind(true, PRE_IMM, CLASS_S)).unwrap().0,
            0x359
        );
        assert_eq!(fused_of(REG_MOVE), Some(FUSED_REG_MOVE));
        assert_eq!(fused_of(DUAL), None);
        assert_eq!(fused_of(load_imm_kind(CLASS_R)), None);
    }

    #[test]
    fn operands_round_trip() {
        let a = xfer_a(15, 9, 0x5F, 3);
        assert_eq!(
            (a_ii(a), a_mi(a), a_ureg(a), a >> LEN_SHIFT),
            (15, 9, 0x5F, 3)
        );
        let dm = Side {
            i: 7,
            m: 3,
            reg: 15,
            write: true,
        };
        let pm = Side {
            i: 15,
            m: 8,
            reg: 0,
            write: false,
        };
        let a = dual_a(dm, pm, 2);
        assert_eq!(dual_sides(a), (dm, pm));
        assert_eq!(a >> LEN_SHIFT, 2);
        assert_eq!(pair_a(0x7F, 0x7F, 8, 3) & 0x3FFF_FFFF, 0x7F7F);
    }
}
