//! Data address generators: index modify with circular buffers, bit-reversed addressing, the
//! DAG1/DAG2 bank offset and the immediate `MODIFY`/`BITREV` instructions (Type 19a).
use super::exec::Decoded;
use super::Core;
use crate::visa::bits;

/// MODE1 bit 0: bit-reversed addressing for `I8`.
const MODE1_BR8: u32 = 1;
/// MODE1 bit 1: bit-reversed addressing for `I0`.
const MODE1_BR0: u32 = 1 << 1;
/// MODE1 bit 24: circular buffer addressing enable.
pub(super) const MODE1_CBUFEN: u32 = 1 << 24;

impl Core {
    /// Register offset of a DAG selector bit: DAG1 uses `I0..I7`/`M0..M7`, DAG2 uses `I8..I15`.
    #[inline]
    pub(super) fn dag_bank(bit: u64) -> usize {
        if bit == 1 {
            8
        } else {
            0
        }
    }

    /// Next DAG index after modifying `i` by `m` with circular-buffer length `l` and base `b`, on
    /// a 214xx core. VERIFIED: ADSP-21489 simulator, `dag_probe.py --target 21489`, 800 of 800
    /// random cases and 595 of 600 boundary cases (the other 5 have `L > 0x8000_0000`).
    ///
    /// The bounds are not cut to 32 bits: `B + L` may exceed `0xFFFF_FFFF`, and a negative step
    /// is taken as the true sum, so a result still below zero after `+L` reads `0xFFFF_FFFF`.
    #[inline]
    pub(super) fn dag_next(i: u32, m: u32, l: u32, b: u32) -> u32 {
        let next = i.wrapping_add(m);
        if l == 0 {
            return next;
        }
        if (m as i32) >= 0 {
            if u64::from(next) >= u64::from(b) + u64::from(l) {
                next.wrapping_sub(l)
            } else {
                next
            }
        } else {
            let sum = i64::from(i) + i64::from(m as i32);
            if sum >= i64::from(b) {
                next
            } else if sum + i64::from(l) < 0 {
                u32::MAX
            } else {
                next.wrapping_add(l)
            }
        }
    }

    /// The SHARC+ form: `B` and `B + L` compared as signed 32-bit words (D1110).
    #[inline]
    pub(super) fn dag_next_plus(i: u32, m: u32, l: u32, b: u32) -> u32 {
        let next = i.wrapping_add(m);
        if l == 0 {
            return next;
        }
        if (m as i32) >= 0 {
            if next as i32 >= b.wrapping_add(l) as i32 {
                next.wrapping_sub(l)
            } else {
                next
            }
        } else if (next as i32) < b as i32 {
            next.wrapping_add(l)
        } else {
            next
        }
    }

    /// The bounds as unsigned 32-bit words (`Core::cb_unsigned32`). ASSUMED: matches no simulator
    /// (232 of 400 cases on the ADSP-21571, 338 of 400 on the 21489).
    #[inline]
    fn dag_next_unsigned32(i: u32, m: u32, l: u32, b: u32) -> u32 {
        let next = i.wrapping_add(m);
        if l == 0 {
            next
        } else if (m as i32) >= 0 {
            if next >= b.wrapping_add(l) {
                next.wrapping_sub(l)
            } else {
                next
            }
        } else if next < b {
            next.wrapping_add(l)
        } else {
            next
        }
    }

    /// Index register `ii` stepped by `delta`. With `circular` the buffer registers `L`/`B` apply.
    #[inline]
    fn stepped(&self, ii: usize, delta: u32, circular: bool) -> u32 {
        let (l, b) = if circular {
            (self.l[ii], self.b[ii])
        } else {
            (0, 0)
        };
        let next = if self.cb_unsigned32 {
            Self::dag_next_unsigned32(self.i[ii], delta, l, b)
        } else if self.sharc_plus {
            Self::dag_next_plus(self.i[ii], delta, l, b)
        } else {
            Self::dag_next(self.i[ii], delta, l, b)
        };
        if circular && l != 0 {
            self.note_cb_wrap(ii, self.i[ii].wrapping_add(delta), next);
        } else if circular && self.sharc_plus {
            self.note_cb_length_zero(ii, self.i[ii], delta, b);
        }
        next
    }

    /// Index register `ii` post-modified by `delta` in a data access: circular buffering applies
    /// only while `MODE1.CBUFEN` is set (PRM 6-11; the firmware sets the bit in its start-up
    /// code, `bit set mode1 0x1c004f8`).
    #[inline]
    pub(super) fn modified_by(&self, ii: usize, delta: u32) -> u32 {
        self.stepped(ii, delta, self.mode1 & MODE1_CBUFEN != 0)
    }

    /// Index register `ii` modified by modify register `mi` (honours its `L` and `B`).
    #[inline]
    pub(super) fn modified(&self, ii: usize, mi: usize) -> u32 {
        self.modified_by(ii, self.m[mi])
    }

    /// The `MODIFY` instructions always apply `L`/`B`, independent of `CBUFEN` (PRM 6-12).
    #[inline]
    pub(super) fn modified_always(&self, ii: usize, delta: u32) -> u32 {
        self.stepped(ii, delta, true)
    }

    /// The address a data access through index `ii` puts out: bit-reversed for `I0` with
    /// `MODE1.BR0` and for `I8` with `BR8`; the register itself is not reversed (PRM 6-25).
    #[inline]
    pub(super) fn dag_out(&self, ii: usize, addr: u32) -> u32 {
        let reversed = match ii {
            0 => self.mode1 & MODE1_BR0 != 0,
            8 => self.mode1 & MODE1_BR8 != 0,
            _ => false,
        };
        if reversed {
            addr.reverse_bits()
        } else {
            addr
        }
    }

    /// Type 19a: `Id = MODIFY(Is, <data32>)` (circular, always) or `Id = BITREV(Is, <data32>)`
    /// (add, then reverse all 32 bits). Fields as printed by ADI's disassembler (VERIFIED on the
    /// firmware word `1600 0000 0028` = `i0 = modify(i0, 0x28)`): G bit 38, source 34..32,
    /// destination `(37..35) XOR (34..32)`, bit 39 selects BITREV.
    pub(super) fn exec_modify_imm(&mut self, d: &Decoded) {
        let w = d.w;
        let bank = Self::dag_bank(bits(w, 38, 38));
        let src = bits(w, 34, 32) as usize + bank;
        let dst = (bits(w, 37, 35) ^ bits(w, 34, 32)) as usize + bank;
        let data = bits(w, 31, 0) as u32;
        self.i[dst] = if bits(w, 39, 39) == 1 {
            self.i[src].wrapping_add(data).reverse_bits()
        } else {
            self.modify_to(src, dst, data)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::core_at_zero;
    use super::*;

    #[test]
    fn dag_addressing_modes_and_circular_buffers() {
        assert_eq!(Core::dag_next(10, 1, 0, 0), 11);
        assert_eq!(Core::dag_next(10, 0xFFFF_FFFF, 0, 0), 9);
        // circular buffer base 100 length 4: 103 + 1 wraps to 100, 100 - 1 wraps to 103
        assert_eq!(Core::dag_next(103, 1, 4, 100), 100);
        assert_eq!(Core::dag_next(100, 0xFFFF_FFFF, 4, 100), 103);
    }

    /// MEASURED on the ADSP-21571 simulator (400 cases, `docs/research/sharc-seq/dag_probe.py`):
    /// SHARC+ compares the stepped index with `B` and `B + L` as signed words, so a negative step
    /// that ends "below zero" wraps. The firmware's multi-tap reverb steps by `0xC0000C56`.
    #[test]
    fn sharc_plus_circular_bounds_are_compared_as_signed_words() {
        let mut c = core_at_zero(&[0x0001]);
        c.mode1 = MODE1_CBUFEN;
        for (plus, delta, expected) in [
            (true, 0xC000_0C56, 0x000B_4800u32.wrapping_add(0xC000_5C56)),
            (true, 0x8000_0010, 0x800B_9810),
            (true, 0x3FFF_F470, 0x400A_EC70),
            (false, 0xC000_0C56, u32::MAX),
        ] {
            c.sharc_plus = plus;
            (c.i[2], c.b[2], c.l[2]) = (0xB4800, 0xB2000, 0x5000);
            assert_eq!(c.modified_by(2, delta), expected, "{plus} {delta:#x}");
        }
    }

    #[test]
    fn unsigned32_bounds_leave_the_flagged_tap_where_it_stepped() {
        let mut c = core_at_zero(&[0x0001]);
        c.mode1 = MODE1_CBUFEN;
        c.cb_unsigned32 = true;
        for plus in [false, true] {
            c.sharc_plus = plus;
            (c.i[2], c.b[2], c.l[2]) = (0x0802_2906, 0x0802_0000, 0x5000);
            assert_eq!(c.modified_by(2, 0xC000_0C56), 0xC802_355C);
        }
        // a negative step below the base still wraps by L
        (c.i[2], c.b[2], c.l[2]) = (0x2000, 0x2000, 0x10);
        assert_eq!(c.modified_by(2, 0xFFFF_FFFF), 0x200F);
    }

    /// ADSP-21489 simulator results (`dag_probe.py --target 21489`): `B + L` does not wrap at 32
    /// bits, and a negative step that stays below zero after `+L` reads `0xFFFF_FFFF`.
    #[test]
    fn circular_bounds_of_the_214xx_are_wider_than_32_bits() {
        let mut c = core_at_zero(&[0x0001]);
        c.mode1 = MODE1_CBUFEN;
        for (i, m, l, b, expected) in [
            (0x4, 0xFFFF_FFC5, 0x10, 0, u32::MAX),
            (0x3E75, 0xFFFF_AF00, 0x5000, 0, 0x3D75),
            (0x797, 0xFFFF_AF00, 0x4000_0000, 0x8000_0000, 0x3FFF_B697),
            (0x6F, 0x000B_203D, 0x5000, 0xFFFF_F000, 0x000B_20AC),
            (0xB_4800, 0xC00B_000D, 0x8_0000, 0x8000_0000, u32::MAX),
        ] {
            (c.i[2], c.l[2], c.b[2]) = (i, l, b);
            assert_eq!(c.modified_by(2, m), expected, "{i:#x} {m:#x} {l:#x} {b:#x}");
        }
    }

    /// `4bbe 04bf` is `r9=dm(i5,m6) [pre-mod]` (FX reverb core `0x123F61`): the access is at
    /// `I5 + M6`, `I5` stays, and the circular buffer does not fold the address back (the
    /// firmware keeps two copies of a buffer `L` words apart and reads the second with it).
    #[test]
    fn pre_modify_with_a_register_does_not_wrap_or_update() {
        let mut c = core_at_zero(&[0x4bbe, 0x04bf]);
        c.mode1 = MODE1_CBUFEN;
        (c.i[5], c.b[5], c.l[5], c.m[6]) = (0x9_0102, 0x9_0100, 4, 4);
        c.dm_write(0x9_0102, 11).unwrap();
        c.dm_write(0x9_0106, 22).unwrap();
        assert!(c.step().is_ok());
        assert_eq!((c.r[9], c.i[5]), (22, 0x9_0102));
    }

    #[test]
    fn bank_offset_and_register_modify() {
        assert_eq!((Core::dag_bank(0), Core::dag_bank(1)), (0, 8));
        let mut c = Core::new(&[]);
        (c.i[9], c.m[10], c.l[9], c.b[9]) = (103, 1, 4, 100);
        assert_eq!(c.modified(9, 10), 104, "linear while CBUFEN is clear");
        c.mode1 = MODE1_CBUFEN;
        assert_eq!(c.modified(9, 10), 100);
        c.mode1 = 0;
        assert_eq!(c.modified_always(9, 1), 100, "MODIFY ignores CBUFEN");
    }

    #[test]
    fn bit_reversed_address_output_for_i0_and_i8_only() {
        let mut c = Core::new(&[]);
        assert_eq!(c.dag_out(0, 0x83000), 0x83000);
        c.mode1 = MODE1_BR0;
        assert_eq!(c.dag_out(0, 0x83000), 0x000C_1000, "PRM listing 6-7");
        assert_eq!(c.dag_out(1, 0x83000), 0x83000);
        assert_eq!(c.dag_out(8, 0x83000), 0x83000);
        c.mode1 = MODE1_BR8;
        assert_eq!(c.dag_out(8, 1), 0x8000_0000);
    }

    /// ADI: `1600 0000 0028` is `i0 = modify(i0, 0x28)`; the circular wrap applies.
    #[test]
    fn immediate_modify_and_bitrev_instructions() {
        let mut c = core_at_zero(&[0x1600, 0x0000, 0x0028]);
        c.i[0] = 0x100;
        assert_eq!(c.step(), Ok(()));
        assert_eq!((c.i[0], c.pc), (0x128, 3));
        // circular: base 0x100, length 0x20: 0x110 + 0x28 wraps to 0x118
        let mut c = core_at_zero(&[0x1600, 0x0000, 0x0028]);
        (c.i[0], c.b[0], c.l[0]) = (0x110, 0x100, 0x20);
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.i[0], 0x118);
        // BITREV (bit 39): I1 = BITREV(I0, 4); destination field 001 XOR source 000
        let mut c = core_at_zero(&[0x1688, 0x0000, 0x0004]);
        c.i[0] = 0x0000_0004;
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.i[1], 8u32.reverse_bits());
    }
}
