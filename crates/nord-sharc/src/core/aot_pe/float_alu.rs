//! Float ALU, multiplier and multifunction ops of a [`Pe`] (`Core::float_alu`, `apply`,
//! `mul_result`, `parallel`).
use super::super::float::{self, Out};
use super::super::float_conv as conv;
use super::super::float_misc as misc;
use super::{Pe, AF};
use crate::visa::bits;

/// Float ALU opcodes of the float multifunction forms, indexed by `op6 & 7` (`multifunction.rs`).
const FLOAT_ALU_OPS: [u8; 8] = [0x81, 0x82, 0xDA, 0xD9, 0x89, 0xB0, 0xE2, 0xE1];

/// `(rm, xm, ym, alu opcode, ra, xa, ya)` of a float multiplier + float ALU multifunction word.
pub(super) fn float_multi(c: u64) -> Option<(u8, u8, u8, u8, u8, u8, u8)> {
    if bits(c, 21, 17) == 0 || bits(c, 21, 21) == 1 || bits(c, 21, 19) != 3 {
        return None;
    }
    let alu = FLOAT_ALU_OPS[bits(c, 18, 16) as usize];
    Some((
        bits(c, 15, 12) as u8,
        bits(c, 7, 6) as u8,
        4 + bits(c, 5, 4) as u8,
        alu,
        bits(c, 11, 8) as u8,
        8 + bits(c, 3, 2) as u8,
        12 + bits(c, 1, 0) as u8,
    ))
}

impl Pe<'_> {
    /// The 40-bit float in register `n` (the extension counts while its tag matches).
    #[inline(always)]
    pub(super) fn f40(&self, n: u8) -> u64 {
        let n = usize::from(n);
        let lo = if self.tag[n] == self.r[n] {
            self.lo[n]
        } else {
            0
        };
        u64::from(self.r[n]) << 8 | u64::from(lo)
    }

    #[inline(always)]
    fn set_f40(&mut self, n: u8, v: u64) {
        let n = usize::from(n);
        self.r[n] = (v >> 8) as u32;
        self.tag[n] = self.r[n];
        self.lo[n] = v as u8;
    }

    /// `Core::apply`: the ALU flags of a float result and the sticky bits they latch.
    #[inline(always)]
    fn apply(&mut self, o: Out) {
        self.set_alu_flags((o.az, o.an, o.av, false, o.as_, o.ai));
        self.sticky |= u32::from(o.au) | u32::from(o.av) << 1 | u32::from(o.ai) << 5;
    }

    #[inline(always)]
    fn float_result(&mut self, n: u8, o: Out) {
        self.set_f40(n, o.v);
        self.apply(o);
    }

    /// `Core::mul_result`: the multiplier flags MN..MI (ASTAT bits 6..9) and sticky MVS/MUS/MIS.
    #[inline(always)]
    pub(super) fn mul_result(&mut self, n: u8, o: Out) {
        self.set_f40(n, o.v);
        let mult =
            u32::from(o.mn) | u32::from(o.mv) << 1 | u32::from(o.mu) << 2 | u32::from(o.mi) << 3;
        (*self.astat) = (*self.astat) & !(0xF << 6) | mult << 6;
        self.sticky |= u32::from(o.mv) << 7 | u32::from(o.mu) << 8 | u32::from(o.mi) << 9;
    }

    /// A float ALU opcode (`Core::float_alu` + the AF update of `exec_compute_op`).
    #[inline(always)]
    pub(super) fn float_alu(&mut self, op: u8, n: u8, x: u8, y: u8) {
        let o = match op {
            0x81 => self.k_add(self.f40(x), self.f40(y), false),
            0x82 => self.k_add(self.f40(x), self.f40(y), true),
            0x89 => float::add(self.f40(x), self.f40(y), false, true, self.mode),
            0x8A => {
                // compare: CACC shifts in `Fx > Fy`, no result register
                let (a, b) = (self.f40(x), self.f40(y));
                self.push_cacc(misc::greater(a, b, self.mode));
                self.apply(misc::compare(a, b, self.mode));
                (*self.astat) |= AF;
                return;
            }
            0xA1 => misc::sign_op(self.f40(x), 0, self.mode),
            0xB0 => misc::sign_op(self.f40(x), 2, self.mode),
            0xC9 | 0xD9 => {
                let iy = if op == 0xD9 {
                    self.r[usize::from(y)] as i32
                } else {
                    0
                };
                let o = conv::to_int(self.f40(x), iy, false, self.mode);
                let n = usize::from(n);
                self.r[n] = o.v as u32;
                self.lo[n] = 0;
                self.apply(o);
                (*self.astat) |= AF;
                return;
            }
            0xC5 => misc::rsqrts(self.f40(x), self.mode),
            0xDA => self.k_from_int(self.r[usize::from(x)] as i32, self.r[usize::from(y)] as i32),
            0xE0..=0xE3 => misc::select_op(self.f40(x), self.f40(y), op & 3, self.mode),
            0xA2 => misc::sign_op(self.f40(x), 1, self.mode),
            _ => misc::recips(self.f40(x), self.mode),
        };
        self.float_result(n, o);
        (*self.astat) |= AF;
    }

    /// `Rm = Fxm * Fym` and `Ra = <float ALU> Fxa, Fya` from the same original registers
    /// (`Core::parallel`): the ALU half runs first and its flags win.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn multi_float(&mut self, rm: u8, xm: u8, ym: u8, alu: u8, ra: u8, xa: u8, ya: u8) {
        let orig = (self.move_src(ra), self.alu_flags());
        self.float_alu(alu, ra, xa, ya);
        let done = (self.move_src(ra), self.alu_flags());
        self.move_dst(ra, orig.0);
        self.set_alu_flags(orig.1);
        let o = self.k_mul(self.f40(xm), self.f40(ym));
        self.mul_result(rm, o);
        self.move_dst(ra, done.0);
        self.set_alu_flags(done.1);
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::check_ops;
    use super::super::*;
    use super::*;
    use crate::core::aot_lower::LoweredOp;

    #[test]
    fn float_ops_equal_the_interpreter_on_random_simd_state() {
        let float_op = |op: &LoweredOp| {
            matches!(
                op,
                LoweredOp::Compute(
                    ComputeOp::FloatAlu { .. }
                        | ComputeOp::FloatMul { .. }
                        | ComputeOp::Multifunction { .. }
                )
            )
        };
        check_ops(Kern::Exact, 4_000, float_op);
        check_ops(Kern::Guarded, 4_000, float_op);
    }

    #[test]
    fn float_multi_decodes_only_the_float_with_float_alu_forms() {
        // the ORG word `F6 = F0 * F6, F0 = F11 - F14`
        let (rm, xm, ym, alu, ra, xa, ya) = float_multi(5_857_326).unwrap();
        assert_eq!((rm, alu, ra), (6, 0x82, 0));
        assert_eq!((xm, ym, xa, ya), (0, 6, 11, 14));
        assert!(float_multi(1 << 21).is_none(), "three-operation form");
        assert!(float_multi(1 << 22).is_none(), "register transfer");
    }
}
