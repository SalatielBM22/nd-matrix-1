//! Shifter ops of a [`Pe`] (`shifter.rs`): shifts, rotate, bit set/clear/toggle/test, field
//! deposit and extract, with the register-form opcode.
use super::super::shifter_bits;
use super::Pe;

/// ASTAT extra bit 14, cleared by every shifter operation.
const SHIFTER_CLEAR: u32 = 1 << 14;

impl Pe<'_> {
    /// The shifter flags `SZ SV SS` of a result (`SS` is always cleared).
    #[inline(always)]
    fn shift_flags(&mut self, zero: bool, overflow: bool) {
        (self.f.sz, self.f.sv, self.f.ss) = (zero, overflow, false);
    }

    /// `Rn = <shifter op> Rx BY ry` with the register-form opcode `op` ([`pe_supports_shift`]
    /// gates them).
    ///
    /// [`pe_supports_shift`]: super::pe_supports_shift
    #[inline(always)]
    pub(in crate::core) fn shift(&mut self, op: u64, n: u8, x: u8, ry: u32) {
        let rx = self.r[usize::from(x)];
        let old = self.r[usize::from(n)];
        let (len, pos) = ((ry >> 6) & 63, ry & 63);
        let bit = ry as i32;
        let bit_ok = (0..32).contains(&bit);
        let r = match op {
            0x00 | 0x20 | 0x04 | 0x24 => {
                let arith = op & 4 != 0;
                let r = shifter_bits::shift(rx, bit, arith) | if op & 0x20 != 0 { old } else { 0 };
                let sv = bit > 0
                    && (!arith
                        || shifter_bits::shift(rx, bit, true) as i32 >> ry.min(31) != rx as i32
                        || (ry >= 32 && (rx != 0 || op & 0x20 != 0)));
                self.shift_flags(r == 0, sv);
                r
            }
            0x08 => {
                let r = rx.rotate_left(bit.rem_euclid(32) as u32);
                self.shift_flags(r == 0, false);
                r
            }
            0xC0 | 0xC4 | 0xC8 => {
                let r = match (bit_ok, op) {
                    (false, _) => rx,
                    (true, 0xC0) => rx | (1 << bit),
                    (true, 0xC4) => rx & !(1 << bit),
                    (true, _) => rx ^ (1 << bit),
                };
                self.shift_flags(r == 0, !bit_ok);
                r
            }
            0xCC => {
                let zero = !bit_ok || (rx >> bit) & 1 == 0;
                self.shift_flags(zero, !bit_ok);
                (*self.astat) &= !SHIFTER_CLEAR;
                return;
            }
            0x44 | 0x4C | 0x64 | 0x6C => {
                let (v, over) = shifter_bits::deposit(rx, len, pos, op & 8 != 0);
                let r = v | if op & 0x20 != 0 { old } else { 0 };
                self.shift_flags(r == 0, over);
                r
            }
            _ => {
                let (r, over) = shifter_bits::extract(rx, len, pos, op & 8 != 0);
                self.shift_flags(r == 0, over);
                r
            }
        };
        self.r[usize::from(n)] = r;
        (*self.astat) &= !SHIFTER_CLEAR;
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::check_ops;
    use super::super::*;
    use crate::core::aot_lower::LoweredOp;
    use crate::core::support::core_with;

    #[test]
    fn shifter_ops_equal_the_interpreter_on_random_simd_state() {
        check_ops(Kern::Exact, 4_000, |op| {
            matches!(
                op,
                LoweredOp::Shift { .. } | LoweredOp::Compute(ComputeOp::Shifter { .. })
            )
        });
    }

    #[test]
    fn bit_set_clear_toggle_and_test_use_the_bit_number() {
        let mut c = core_with(&[0x0001]);
        c.r[1] = 0b1010;
        let mut pe = Pe::load(&mut c, false);
        pe.shift(0xC0, 0, 1, 0); // BSET bit 0
        assert_eq!(pe.r[0], 0b1011);
        pe.shift(0xC4, 0, 1, 1); // BCLR bit 1
        assert_eq!(pe.r[0], 0b1000);
        pe.shift(0xC8, 0, 1, 3); // BTGL bit 3
        assert_eq!(pe.r[0], 0b0010);
        pe.shift(0xCC, 0, 1, 1); // BTST bit 1: no result register
        assert_eq!((pe.r[0], pe.f.sz, pe.f.sv), (0b0010, false, false));
        pe.shift(0xCC, 0, 1, 40); // out of range: SV
        assert!(pe.f.sz && pe.f.sv);
    }
}
