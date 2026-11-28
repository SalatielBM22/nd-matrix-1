//! OWNER: W1-XALU. The twelve specialised data-processing arms (`k::MOV_IMM..=k::ORR_IMM`), one
//! `#[inline(always)]` function per kind: `exec_alu::special` dispatches to them for `exec_dp`, the
//! flat executor loop (`exec/flat.rs`) and the fused compare-and-guard arms call them directly.
//! Semantics and mutation sites (311, 312, 313) are those documented in `exec_alu.rs`.

use super::{mutant, nz, nzcv, put, reg, sub_flags, Regs};
use crate::cpu::alu::add_c;
use crate::machine::sb::uop::Uop;

/// `mov rd, #imm`.
#[inline(always)]
pub(in crate::machine::sb) fn mov_imm(r: &mut Regs, u: &Uop) {
    put(r, u.rd, u.imm);
}

/// `mov rd, rm` (lsl #0, no flags).
#[inline(always)]
pub(in crate::machine::sb) fn mov_reg(r: &mut Regs, u: &Uop) {
    put(r, u.rd, reg(r, u.rm));
}

/// `mvn rd, #imm`.
#[inline(always)]
pub(in crate::machine::sb) fn mvn_imm(r: &mut Regs, u: &Uop) {
    put(r, u.rd, if mutant(312) { u.imm } else { !u.imm });
}

/// `add rd, rn, #imm`.
#[inline(always)]
pub(in crate::machine::sb) fn add_imm(r: &mut Regs, u: &Uop) {
    put(r, u.rd, reg(r, u.rn).wrapping_add(u.imm));
}

/// `sub rd, rn, #imm`.
#[inline(always)]
pub(in crate::machine::sb) fn sub_imm(r: &mut Regs, u: &Uop) {
    put(r, u.rd, reg(r, u.rn).wrapping_sub(u.imm));
}

/// `add rd, rn, rm` (lsl #0).
#[inline(always)]
pub(in crate::machine::sb) fn add_reg(r: &mut Regs, u: &Uop) {
    put(r, u.rd, reg(r, u.rn).wrapping_add(reg(r, u.rm)));
}

/// `sub rd, rn, rm` (lsl #0).
#[inline(always)]
pub(in crate::machine::sb) fn sub_reg(r: &mut Regs, u: &Uop) {
    put(r, u.rd, reg(r, u.rn).wrapping_sub(reg(r, u.rm)));
}

/// `orr rd, rn, #imm`.
#[inline(always)]
pub(in crate::machine::sb) fn orr_imm(r: &mut Regs, u: &Uop) {
    put(r, u.rd, reg(r, u.rn) | u.imm);
}

/// `cmp rn, #imm` (reads `rn` and `imm` of `u`, so a fused uop passes itself).
#[inline(always)]
pub(in crate::machine::sb) fn cmp_imm(r: &Regs, f: &mut u8, u: &Uop) {
    if mutant(311) {
        let (res, carry, ovf) = add_c(reg(r, u.rn), u.imm, false);
        *f = nzcv(res, carry, ovf);
    } else {
        *f = sub_flags(reg(r, u.rn), u.imm);
    }
}

/// `cmp rn, rm`.
#[inline(always)]
pub(in crate::machine::sb) fn cmp_reg(r: &Regs, f: &mut u8, u: &Uop) {
    *f = sub_flags(reg(r, u.rn), reg(r, u.rm));
}

/// `tst rn, #imm`: the shifter carry is C when `sh` bit 0 is set (rotation 0), else bit 31 of `imm`.
#[inline(always)]
pub(in crate::machine::sb) fn tst_imm(r: &Regs, f: &mut u8, u: &Uop) {
    let carry = if u.sh & 1 != 0 {
        *f & 2 != 0
    } else {
        u.imm >> 31 != 0
    };
    *f = nz(reg(r, u.rn) & u.imm) | ((carry as u8) << 1) | (*f & 1);
}

/// `tst rn, rm` (lsl #0: the shifter carry is the old C).
#[inline(always)]
pub(in crate::machine::sb) fn tst_reg(r: &Regs, f: &mut u8, u: &Uop) {
    let keep = if mutant(313) { 1 } else { 3 };
    *f = nz(reg(r, u.rn) & reg(r, u.rm)) | (*f & keep);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::sb::uop::k;

    fn uop(kind: u8, rd: u8, rn: u8, rm: u8, imm: u32) -> Uop {
        let mut u = Uop::new(kind, 0x1000);
        (u.rd, u.rn, u.rm, u.imm) = (rd, rn, rm, imm);
        u
    }

    #[test]
    fn each_arm_writes_what_its_instruction_writes() {
        let mut r = [0u32; 16];
        r[1] = 0xF0;
        r[2] = 7;
        mov_imm(&mut r, &uop(k::MOV_IMM, 0, 0, 0, 5));
        assert_eq!(r[0], 5);
        mov_reg(&mut r, &uop(k::MOV_REG, 3, 0, 1, 0));
        assert_eq!(r[3], 0xF0);
        mvn_imm(&mut r, &uop(k::MVN_IMM, 4, 0, 0, 0xFF));
        assert_eq!(r[4], !0xFF);
        add_imm(&mut r, &uop(k::ADD_IMM, 5, 1, 0, 0x10));
        sub_imm(&mut r, &uop(k::SUB_IMM, 6, 1, 0, 0x10));
        add_reg(&mut r, &uop(k::ADD_REG, 7, 1, 2, 0));
        sub_reg(&mut r, &uop(k::SUB_REG, 8, 1, 2, 0));
        orr_imm(&mut r, &uop(k::ORR_IMM, 9, 2, 0, 0x100));
        assert_eq!(r[5..10], [0x100, 0xE0, 0xF7, 0xE9, 0x107]);
    }

    #[test]
    fn compares_and_tests_set_the_nibble_as_the_interpreter_does() {
        let mut r = [0u32; 16];
        r[1] = 5;
        r[2] = 5;
        let mut f = 0u8;
        cmp_imm(&r, &mut f, &uop(k::CMP_IMM, 0, 1, 0, 5));
        assert_eq!(f, 0b0110, "Z and C: equal, no borrow");
        cmp_reg(&r, &mut f, &uop(k::CMP_REG, 0, 1, 2, 0));
        assert_eq!(f, 0b0110);
        let mut u = uop(k::TST_IMM, 0, 1, 0, 0x8000_0000);
        tst_imm(&r, &mut f, &u);
        assert_eq!(f & 0b1100, 0b0100, "5 & 0x80000000 is zero");
        assert_eq!(f & 2, 2, "shifter carry is bit 31 of the immediate");
        u.sh = 1;
        f = 0;
        tst_imm(&r, &mut f, &u);
        assert_eq!(f & 2, 0, "rotation 0 keeps the old C");
        f = 0b0011;
        tst_reg(&r, &mut f, &uop(k::TST_REG, 0, 1, 2, 0));
        assert_eq!(f, 0b0011, "C and V survive, N and Z follow the result");
    }
}
