//! Barrel shifter of [`Core`]: shifts, rotates, single-bit operations, field deposit and extract,
//! and the exponent and leading-bit counts (programming reference rev 2.4, section 11, "Shifter
//! and Shift Immediate Computations").
//!
//! Operands are the 32-bit fixed-point fields only (the 8-bit extension field is not modelled).
//! The bit FIFO operations (`BITDEP`, `BITEXT`, `BFFWRP`) live in `bitfifo.rs`.
use super::bitfifo::{BFFWRP_WRITE, BITDEP, BITEXT, BITEXT_NU};
use super::exec::Decoded;
use super::shifter_bits::{deposit, extract, fpack, funpack, shift};
use super::{sign_extend, Core, Fault};
use crate::visa::bits;

/// Register-form shifter opcode of a shift-immediate operation code (bits 21..16 of the `0x02`
/// word), VERIFIED against ADI's disassembler for all 64 codes (docs 5.34); `bitext`, `bitdep`
/// and `bffwrp` (bit FIFO) are not modelled.
fn immediate_to_register_op(op6: u64) -> Option<u64> {
    Some(match op6 {
        0 => 0x00,
        1 => 0x04,
        2 => 0x08,
        8 => 0x20,
        9 => 0x24,
        16 => 0x40,
        17 => 0x44,
        18 => 0x48,
        19 => 0x4C,
        20 => BITEXT,
        22 => BITEXT_NU,
        25 => 0x64,
        27 => 0x6C,
        29 => BITDEP,
        31 => BFFWRP_WRITE,
        48 => 0xC0,
        49 => 0xC4,
        50 => 0xC8,
        51 => 0xCC,
        _ => return None,
    })
}

/// Register-form `(opcode, Rn, Rx, Ry value)` of the `0x02` shift-immediate word `w` (see
/// [`Core::exec_shift_imm`]); `None` for an operation code that is not modelled.
pub(super) fn shift_imm_params(w: u64) -> Option<(u64, usize, usize, u32)> {
    shift_imm_params_for(w, false)
}

/// Whether the shift-immediate word `w` means something else on a SHARC+ core than on the 21489:
/// the word has bit 22 set (SHARC+ does nothing), or its operation is a count shift (`LSHIFT`,
/// `ASHIFT`, `ROT` and their OR forms) whose 12-bit immediate has a high nibble and a positive low
/// byte (SHARC+ shifts by 32 or more). The JIT, AOT and uop lowerings keep such a word as an
/// interpreter step, so one translated block is right for both kinds of core. The rule is the one
/// of [`Core::exec_shift_imm`] and [`shift_imm_params_for`], checked on every case of the SHARC+
/// census by `census_plus_engines.rs`.
pub(super) fn shift_imm_plus_differs(w: u64) -> bool {
    if bits(w, 22, 22) == 1 {
        return true;
    }
    shift_imm_params_for(w, true) != shift_imm_params_for(w, false)
}

/// [`shift_imm_params`] for a SHARC+ core when `plus` is set.
///
/// VERIFIED (ADSP-21571 simulator, group `shiftA` of `plus_probe_gen2.py`, replayed from
/// `plus_probe_cases.txt` as a sample: 220 of 704 cases, `plus_probe_select.py`; LSHIFT and ASHIFT,
/// 16 high nibbles x 11 low bytes x 2 states): the count is the signed low byte when bit 7 is set
/// (`0x1FF` is -1) and when the high nibble is clear; a positive low byte with a high nibble set
/// (`0x100`, `0x201` ...) gives a count of 32 or more, so the result is 0 (ASHIFT left, same). The
/// 21489 rule (signed low byte always, `BY 256` shifts by 0) stays for `plus = false`.
pub(super) fn shift_imm_params_for(w: u64, plus: bool) -> Option<(u64, usize, usize, u32)> {
    let data = ((bits(w, 30, 27) << 8) | bits(w, 15, 8)) as u32;
    let (n, x) = (bits(w, 7, 4) as usize, bits(w, 3, 0) as usize);
    let op = immediate_to_register_op(bits(w, 21, 16))?;
    let ry = if matches!(op, 0x00 | 0x04 | 0x08 | 0x20 | 0x24) {
        // VERIFIED (CCES 2.12.1 ADSP-21489 simulator, `census_probe.py` on 75 shift-immediate
        // shapes x 3 states, `census_extra_cases.txt`): LSHIFT, ASHIFT, ROT and their OR forms take
        // an 8-bit signed count; bits 11..8 of the immediate are ignored (`BY 256` shifts by 0).
        if plus && data > 0x7F && data & 0x80 == 0 {
            0x100 // high bits set with a positive low byte: a count of 32 or more (result 0)
        } else {
            sign_extend(data & 0xFF, 8)
        }
    } else {
        data
    };
    Some((op, n, x, ry))
}

impl Core {
    /// Opcode `0x02`: `[IF cond] Rn = <shifter op> Rx BY <immediate>`. The 12-bit immediate is the
    /// signed shift amount, the bit position, or `len6:bit6` packed exactly like the register form.
    pub(super) fn exec_shift_imm(&mut self, d: &Decoded) -> Result<(), Fault> {
        // VERIFIED (ADSP-21571 simulator, group `shiftB` of `plus_probe_gen2.py`, 320 cases, LSHIFT
        // and FEXT with word bits 26..22 = 0 .. 31; the replay keeps 40 of them: 0, 1, 22, 23): a
        // plain `0x02` shift-immediate word with bit 22 set writes no register and leaves SZ, SV,
        // SS alone on SHARC+ (the firmware's `IF EQ R0 = FEXT R12 BY 0:4` is such a word). The
        // 21489 model executes it. Bits 26..23 do not matter.
        if self.sharc_plus && d.kind() == crate::visa::Kind::T6n && bits(d.w, 22, 22) == 1 {
            return Ok(());
        }
        let Some((op, n, x, ry)) = shift_imm_params_for(d.w, self.sharc_plus) else {
            return self.unmodelled(d.pc, &d.insn);
        };
        self.on_each_pe(d, d.cond_ok, d.cond_y, |core| {
            core.shifter_op(op, n, core.r[x], ry)
        })
    }

    /// Type 6a: `[IF cond] <shift immediate>, DM|PM(Ii, Mm) <-> Rn` with the shift fields of the
    /// `0x02` form and a post-modify data move: PM select bit 32 (DAG2), index 43..41, modify
    /// 40..38, direction bit 31 (1 = store), register 26..23. VERIFIED against ADI's `elfdump`
    /// on 24 shift-and-move instructions (docs 5.36). The store reads its register before the
    /// shift writes.
    pub(super) fn exec_shift_move(&mut self, d: &Decoded) -> Result<(), Fault> {
        let w = d.w;
        let bank = Self::dag_bank(bits(w, 32, 32));
        let ii = bits(w, 43, 41) as usize + bank;
        let mi = bits(w, 40, 38) as usize + bank;
        let (addr, next_i) = (self.i[ii], self.modified(ii, mi));
        let ureg = bits(w, 26, 23) as u8;
        let captured = self.capture(ureg);
        self.exec_shift_imm(d)?;
        if d.cond_ok {
            self.mem_transfer_with(d, addr, ureg, bits(w, 31, 31) == 1, captured)?;
            self.i[ii] = next_i;
        }
        Ok(())
    }

    pub(super) fn set_shifter_flags(&mut self, sz: bool, sv: bool, ss: bool) {
        self.flags.sz = sz;
        self.flags.sv = sv;
        self.flags.ss = ss;
    }

    /// Executes a shifter operation (compute unit 2, Table 12-11 opcodes). Returns false for the
    /// forms not modelled, leaving the state unchanged.
    pub(super) fn shifter(&mut self, op: u64, n: usize, x: usize, y: usize) -> bool {
        self.shifter_op(op, n, self.r[x], self.r[y])
    }

    /// [`Core::shifter`] with the operand values given (register or immediate form).
    ///
    /// VERIFIED (census diff, 600+ cases of ASHIFT, LSHIFT, FEXT, FDEP, BTGL, BCLR, FPACK, FUNPACK,
    /// EXP ...): every shifter operation clears SF (ASTAT bit 14).
    pub(super) fn shifter_op(&mut self, op: u64, n: usize, rx: u32, ry: u32) -> bool {
        let ok = self.shifter_unit(op, n, rx, ry);
        if ok {
            self.sys.astat_extra[0] &= !(1 << 14);
        }
        ok
    }
}

mod unit;

#[cfg(test)]
mod tests {
    /// SHARC+ (ADSP-21571 simulator): `r0 = lshift r12 by 0x100` gives 0 (21489: shifts by 0), and
    /// a shift-immediate word with bit 22 set does nothing.
    #[test]
    fn sharc_plus_shift_immediate_counts_and_bit_22() {
        use super::super::support::core_at_zero;
        for (plus, want) in [(false, 1), (true, 0)] {
            let mut c = core_at_zero(&[0x023E, 0x0800, 0x000C]);
            (c.sharc_plus, c.r[12], c.r[0]) = (plus, 1, 9);
            assert_eq!(c.step(), Ok(()));
            assert_eq!(c.r[0], want, "plus = {plus}");
        }
        let mut c = core_at_zero(&[0x023E, 0x0040, 0x000C]);
        (c.sharc_plus, c.r[12], c.r[0]) = (true, 7, 5);
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.r[0], 5, "bit 22: no write");
        let mut c = core_at_zero(&[0x023E, 0x0040, 0x000C]);
        (c.r[12], c.r[0]) = (7, 5);
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.r[0], 7, "the 21489 model still executes it");
        for (data, want) in [(0xFF_u32, 0x4), (0x1FF, 0x4), (0x201, 0)] {
            let (hi, lo) = ((data >> 8) as u16, (data & 0xFF) as u16);
            let mut c = core_at_zero(&[0x023E, hi << 11, lo << 8 | 0xC]);
            (c.sharc_plus, c.r[12]) = (true, 8);
            assert_eq!(c.step(), Ok(()));
            assert_eq!(c.r[0], want, "data {data:#x}");
        }
    }

    /// ADI: `8b7e 3011 4650` is `r5=fdep r0 by 0x6:0x19, r0=dm(i5,m5)`: the shift reads the old R0
    /// and the load then replaces it; I5 is post-modified by M5.
    #[test]
    fn shift_immediate_with_a_data_move() {
        use super::super::support::core_at_zero;
        let mut c = core_at_zero(&[0x8b7e, 0x3011, 0x4650]);
        (c.i[5], c.m[5]) = (0x9_0100, 4);
        c.r[0] = 0x0000_0003;
        c.dm_write(0x9_0100, 0x55).unwrap();
        assert_eq!(c.step(), Ok(()));
        assert_eq!(
            c.r[5],
            3 << 6,
            "R5 = FDEP R0 BY 6:25 (the low 25 bits of 3 at bit 6)"
        );
        assert_eq!(c.r[0], 0x55, "R0 = DM(I5, M5)");
        assert_eq!((c.i[5], c.pc), (0x9_0104, 3));
        // a failing condition skips the whole instruction: `if eq` with AZ clear (cond 0)
        let mut c = core_at_zero(&[0x8b00, 0x3011, 0x4650]);
        (c.i[5], c.m[5]) = (0x9_0100, 4);
        c.r[0] = 3;
        c.dm_write(0x9_0100, 0x55).unwrap();
        assert_eq!(c.step(), Ok(()));
        assert_eq!((c.r[5], c.r[0], c.i[5]), (0, 3, 0x9_0100));
    }

    /// ADI `elfdump` ground truth: `023e 1010 1810` is `r1=fext r0 by 0x18:0x8`, `023e 3011 0700`
    /// is `r0=fdep r0 by 0x7:0x18`, `023e 7801 ff11` is `r1=ashift r1 by 0xffffffff`.
    #[test]
    fn shift_immediate_words_match_the_adi_disassembly() {
        use super::super::support::core_at_zero;
        // r1 = fext r0 by 0x18:0x8: top byte of R0
        let mut c = core_at_zero(&[0x023e, 0x1010, 0x1810]);
        c.r[0] = 0xAB12_3456;
        assert_eq!(c.step(), Ok(()));
        assert_eq!((c.r[1], c.pc), (0xAB, 3));
        // r0 = fdep r0 by 0x7:0x18: 24 bits of R0 deposited at bit 7
        let mut c = core_at_zero(&[0x023e, 0x3011, 0x0700]);
        c.r[0] = 0x00AB_CDEF;
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.r[0], 0x00AB_CDEF << 7);
        // r1 = ashift r1 by -1 (data12 = 0xfff)
        let mut c = core_at_zero(&[0x023e, 0x7801, 0xff11]);
        c.r[1] = 0x8000_0002;
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.r[1], 0xC000_0001);
        // r4 = btgl r4 by 0
        let mut c = core_at_zero(&[0x023e, 0x0032, 0x0044]);
        c.r[4] = 0x10;
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.r[4], 0x11);
        // r3 = bitext 0x5 is a bit FIFO form (see bitfifo.rs); FPACK stays unmodelled
        let mut c = core_at_zero(&[0x023e, 0x0014, 0x0535]);
        assert_eq!(c.step(), Ok(()));
        assert_eq!(c.r[3], 0);
    }
}
