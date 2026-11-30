//! The shifter datapath of [`Core`]: shifts, rotates, single-bit operations, field deposit and
//! extract, FPACK / FUNPACK and the exponent and leading-bit counts, one opcode per match arm.
use super::super::Core;
use super::{deposit, extract, fpack, funpack, shift};

impl Core {
    pub(super) fn shifter_unit(&mut self, op: u64, n: usize, rx: u32, ry: u32) -> bool {
        let old = self.r[n];
        let (len, pos) = ((ry >> 6) & 63, ry & 63);
        let bit = ry as i32;
        let bit_ok = (0..32).contains(&bit);
        let result = match op {
            // LSHIFT / ASHIFT / ROT by Ry (positive left), with the OR variants
            0x00 | 0x20 | 0x04 | 0x24 => {
                let arith = op & 4 != 0;
                let r = shift(rx, ry as i32, arith) | if op & 0x20 != 0 { old } else { 0 };
                // VERIFIED (simulator): LSHIFT sets SV for any left shift, ASHIFT only when the
                // shifted value no longer equals the operand (a significant bit was lost)
                let left = (ry as i32) > 0;
                let sv = left
                    && (!arith
                        || shift(rx, ry as i32, true) as i32 >> ry.min(31) != rx as i32
                        || (ry >= 32 && (rx != 0 || op & 0x20 != 0)));
                self.set_shifter_flags(r == 0, sv, false);
                r
            }
            0x08 => {
                let r = rx.rotate_left((ry as i32).rem_euclid(32) as u32);
                self.set_shifter_flags(r == 0, false, false);
                r
            }
            // BSET, BCLR, BTGL: one bit by position Ry; out of range leaves the operand
            0xC0 | 0xC4 | 0xC8 => {
                let r = match (bit_ok, op) {
                    (false, _) => rx,
                    (true, 0xC0) => rx | (1 << bit),
                    (true, 0xC4) => rx & !(1 << bit),
                    (true, _) => rx ^ (1 << bit),
                };
                // VERIFIED: SV for a position outside 0..31
                self.set_shifter_flags(r == 0, !bit_ok, false);
                r
            }
            0xCC => {
                // BTST: SZ set when the bit is 0 or the position is off-scale; no result
                let zero = !bit_ok || (rx >> bit) & 1 == 0;
                self.set_shifter_flags(zero, !bit_ok, false);
                return true;
            }
            // FDEP / FEXT, with (SE) = bit 3 and OR = bit 5
            0x44 | 0x4C | 0x64 | 0x6C => {
                let (v, over) = deposit(rx, len, pos, op & 8 != 0);
                let r = v | if op & 0x20 != 0 { old } else { 0 };
                self.set_shifter_flags(r == 0, over, false);
                r
            }
            0x40 | 0x48 => {
                let (r, over) = extract(rx, len, pos, op & 8 != 0);
                self.set_shifter_flags(r == 0, over, false);
                r
            }
            // EXP, EXP (EX): the two's complement of (leading sign bits - 1)
            0x80 | 0x84 => {
                let sign = rx >> 31 == 1;
                let leading = if sign {
                    rx.leading_ones()
                } else {
                    rx.leading_zeros()
                };
                let extended = op == 0x84 && self.flags.av;
                let exp = if extended { 1 } else { 1 - leading as i32 };
                let ss = if op == 0x84 {
                    self.flags.av ^ sign
                } else {
                    sign
                };
                self.set_shifter_flags(exp == 0, false, ss);
                exp as u32
            }
            0x90 => {
                let (packed, overflow) = fpack(rx);
                self.set_shifter_flags(false, overflow, false);
                packed
            }
            0x94 => {
                self.set_shifter_flags(false, false, false);
                funpack(rx)
            }
            0x88 | 0x8C => {
                let count = if op == 0x88 {
                    rx.leading_zeros()
                } else {
                    rx.leading_ones()
                };
                let msb = rx >> 31 == 1;
                self.set_shifter_flags(msb == (op == 0x88), count == 32, false);
                count
            }
            // bit FIFO: BITEXT (NU), BFFWRP read, BITDEP, BFFWRP write
            0x50 | 0x58 | 0x70 | 0x74 | 0x7C => return self.bitfifo_op(op, n, rx, ry),
            _ => return false,
        };
        self.r[n] = result;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compute word of a shifter operation `Rn = op Rx BY Ry`.
    fn word(op: u64, n: u64, x: u64, y: u64) -> u64 {
        (2 << 20) | (op << 12) | (n << 8) | (x << 4) | y
    }

    fn run(op: u64, rx: u32, ry: u32, old: u32) -> (Core, u32) {
        let mut c = Core::new(&[]);
        (c.r[1], c.r[2], c.r[3]) = (rx, ry, old);
        assert!(c.compute(word(op, 3, 1, 2)), "op {op:#x}");
        let r = c.r[3];
        (c, r)
    }

    #[test]
    fn logical_and_arithmetic_shifts_by_a_signed_amount() {
        assert_eq!(run(0x00, 0x8000_0001, 4, 0).1, 0x0000_0010);
        assert_eq!(run(0x00, 0x8000_0000, (-4i32) as u32, 0).1, 0x0800_0000);
        assert_eq!(run(0x04, 0x8000_0000, (-4i32) as u32, 0).1, 0xF800_0000);
        assert_eq!(run(0x00, 1, 40, 0).1, 0, "off-scale left");
        assert_eq!(run(0x04, 0x8000_0000, (-40i32) as u32, 0).1, 0xFFFF_FFFF);
        assert_eq!(run(0x20, 1, 4, 0x100).1, 0x110, "OR variant");
        let (c, _) = run(0x00, 1, 0, 0);
        assert!(!c.flags.sz && !c.flags.sv);
        let (c, _) = run(0x00, 1, 40, 0);
        assert!(c.flags.sz && c.flags.sv);
    }

    #[test]
    fn rotate_and_single_bit_operations() {
        assert_eq!(run(0x08, 0x8000_0001, 1, 0).1, 0x0000_0003);
        assert_eq!(run(0x08, 0x8000_0001, (-1i32) as u32, 0).1, 0xC000_0000);
        assert_eq!(run(0xC0, 0, 5, 0).1, 0x20);
        assert_eq!(run(0xC4, 0xFF, 0, 0).1, 0xFE);
        assert_eq!(run(0xC8, 0x10, 4, 0).1, 0);
        assert_eq!(run(0xC0, 7, 32, 0).1, 7, "position off-scale: no change");
        assert!(run(0xC0, 7, 32, 0).0.flags.sv);
        // BTST sets SZ for a 0 bit and clears it for a 1 bit
        assert!(run(0xCC, 0b10, 0, 99).0.flags.sz);
        assert!(!run(0xCC, 0b10, 1, 99).0.flags.sz);
        assert_eq!(run(0xCC, 0b10, 1, 99).1, 99, "BTST writes no register");
    }

    #[test]
    fn field_deposit_matches_the_manual_example() {
        // len6 = 14, bit6 = 13: 14 bits of Rx land in Rn bits 26..13 (manual figure 11-1)
        let ry = (14 << 6) | 13;
        let rx = 0x0000_3FFF | 0xFFFF_0000;
        let (c, r) = run(0x44, rx, ry, 0);
        assert_eq!(r, 0x3FFF << 13);
        assert!(!c.flags.sv);
        // deposit running off the left end sets SV
        assert!(run(0x44, 0xFF, (16 << 6) | 20, 0).0.flags.sv);
        // sign extension: field 0b100 (3 bits) at bit 4 fills the bits above
        assert_eq!(run(0x4C, 0b100, (3 << 6) | 4, 0).1, 0xFFFF_FFC0);
        // OR variant keeps the other bits of Rn
        assert_eq!(run(0x64, 0b11, (2 << 6) | 4, 0x1).1, 0x31);
    }

    #[test]
    fn field_extract_and_sign_extend() {
        let ry = (8 << 6) | 4; // 8 bits from bit 4
        assert_eq!(run(0x40, 0x0000_0ABC, ry, 0).1, 0xAB);
        assert_eq!(
            run(0x48, 0x0000_0F8C, ry, 0).1,
            0xFFFF_FFF8,
            "0xF8 sign-extends"
        );
        assert!(run(0x40, 0xFFFF_FFFF, (16 << 6) | 20, 0).0.flags.sv);
    }

    /// Values worked out from the reference's description of the short float format.
    #[test]
    fn fpack_funpack_through_the_compute_unit() {
        let mut c = Core::new(&[]);
        c.r[1] = 1.0f32.to_bits();
        assert!(c.compute(word(0x90, 3, 1, 0)));
        assert_eq!(c.r[3], 0x3800);
        assert!(c.compute(word(0x94, 4, 3, 0)));
        assert_eq!(f32::from_bits(c.r[4]), 1.0);
        c.r[1] = 1.0e10f32.to_bits();
        assert!(c.compute(word(0x90, 3, 1, 0)));
        assert!(c.flags.sv, "overflow sets SV");
    }

    #[test]
    fn exponent_and_leading_bit_counts() {
        assert_eq!(run(0x80, 0x0000_0001, 0, 0).1 as i32, -30);
        assert_eq!(run(0x80, 0x4000_0000, 0, 0).1 as i32, 0);
        assert!(run(0x80, 0x4000_0000, 0, 0).0.flags.sz);
        assert_eq!(run(0x80, 0xFFFF_FFFF, 0, 0).1 as i32, -31);
        assert!(run(0x80, 0xFFFF_FFFF, 0, 0).0.flags.ss);
        assert_eq!(run(0x88, 0x0000_FFFF, 0, 0).1, 16);
        assert_eq!(run(0x8C, 0xFFF0_0000, 0, 0).1, 12);
        assert!(run(0x88, 0, 0, 0).0.flags.sv, "LEFTZ of 0 is 32");
        let mut c = Core::new(&[]);
        c.flags.av = true;
        c.r[1] = 0x4000_0000;
        assert!(c.compute(word(0x84, 3, 1, 2)));
        assert_eq!(c.r[3], 1, "EXP (EX) reports the ALU overflow bit");
    }

    #[test]
    fn a_shifter_operation_clears_sf() {
        // census diff: ASHIFT, FEXT, FDEP ... clear ASTAT bit 14
        let mut c = Core::new(&[]);
        c.sys.astat_extra[0] = 1 << 14;
        c.r[1] = 3;
        assert!(c.shifter(0x00, 2, 1, 1)); // R2 = LSHIFT R1 BY R1
        assert_eq!(c.sys.astat_extra[0] >> 14 & 1, 0);
    }
}
