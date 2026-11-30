//! DAG side effects outside plain address arithmetic: broadcast register loads (`MODE1`
//! `BDCST1`/`BDCST9`) and the circular buffer overflow interrupts `CB7I`/`CB15I` with their
//! sticky bits `CB7S`/`CB15S`.
//!
//! Broadcast (PRM 6-24, A-6): a data register load indexed with `I1` (`BDCST1`, MODE1 bit 23)
//! or `I9` (`BDCST9`, bit 22) writes the named register and its complement in the other
//! processing element with the same word, whatever `PEYEN` says. Loads into universal registers
//! that are not data registers and all stores are unaffected. The firmware sets both bits in
//! every section (`bit set mode1 0xe00000`).
//!
//! Overflow (PRM 6-30, 6-31, A-21): when a circular buffer operation on `I7` or `I15` wraps the
//! index past the end (or below the start) of its buffer, `STKYx.CB7S`/`CB15S` (bits 17/18) is
//! set and `CB7I`/`CB15I` (vectors 30/31) is latched. The wrap is noted while the address is
//! computed (`Core::cb_wrap`) and latched when the instruction ends.
//!
//! Provenance: MODE1 bit numbers and semantics are PRM text (Table A-1); not measured on
//! hardware (ASSUMED for the exact trigger on a wrap with `L = 0`, the PRM says the interrupt
//! then occurs at every change of `I7` after it crossed `B7`: not modelled).
use super::Core;

/// MODE1 bit 22 (`BDCST9`) and bit 23 (`BDCST1`).
const MODE1_BDCST9: u32 = 1 << 22;
const MODE1_BDCST1: u32 = 1 << 23;
/// STKYx bits `CB7S` and `CB15S`.
const CB7S: u32 = 1 << 17;
const CB15S: u32 = 1 << 18;
/// Interrupt vector numbers of `CB7I` and `CB15I` (Table B-2).
const CB7I: u8 = 30;
const CB15I: u8 = 31;

impl Core {
    /// Whether loads through index register `ii` are broadcast.
    #[inline]
    fn broadcasting(&self, ii: usize) -> bool {
        (ii == 1 && self.mode1 & MODE1_BDCST1 != 0) || (ii == 9 && self.mode1 & MODE1_BDCST9 != 0)
    }

    /// After a load of universal register `ureg` through index `ii`: with broadcast enabled for
    /// that index, copies the loaded data register to its complement.
    #[inline]
    pub(super) fn broadcast_load(&mut self, ii: usize, ureg: u8, write: bool) {
        if write || !self.broadcasting(ii) || !matches!(ureg >> 4, 0 | 5) {
            return;
        }
        let v = self.read_ureg(ureg);
        let n = ureg & 15;
        self.write_ureg(n, v);
        self.write_ureg(0x50 | n, v);
    }

    /// Records that a circular buffer operation on `ii` wrapped (`plain` is the unwrapped sum).
    #[inline]
    pub(super) fn note_cb_wrap(&self, ii: usize, plain: u32, wrapped: u32) {
        if wrapped != plain && (ii == 7 || ii == 15) {
            self.cb_wrap
                .set(self.cb_wrap.get() | if ii == 7 { 1 } else { 2 });
        }
    }

    /// SHARC+ with `L = 0` on `I7`/`I15`: records the sticky overflow of a circular-buffer step.
    ///
    /// VERIFIED (ADSP-21571 simulator, group `mod` of `plus_probe_gen1.py`, 298 `MODIFY` cases over
    /// I3, I6, I7, I11, I15 with `L` 0 and 16, steps -32 .. 32, plus group `modmem`, `dm(Ii, M1)`
    /// with CBUFEN; replayed from `plus_probe_cases.txt` by `census_regress.rs`): the buffer `[B, B
    /// + L)` is empty, and a step of zero or more that ends above `B + L`, or a negative step that
    /// ends below `B`, sets CB7S / CB15S. The ADSP-21489 simulator sets nothing here (its census
    /// agreed with the model, `L = 0` there is a plain linear index).
    /// ASSUMED: the two equality cases, the end landing exactly on `B + L = B` (`new == B` counts
    /// as over for a step of zero or more and as inside for a negative step): no probe lands on it
    /// (`plus_probe_gen1.py` has `L = 0` with `B` 0 or `I - 16`, steps of 0, +-1, +-4, +-32).
    /// Pinned by `length_zero_boundary_cases_follow_the_model_rule`; a probe with `B = I + step` on
    /// the CCES simulator would settle it.
    /// ASSUMED: the interrupt `CB7I` / `CB15I` is not latched for this case (not probed).
    #[inline]
    pub(super) fn note_cb_length_zero(&self, ii: usize, old: u32, delta: u32, base: u32) {
        let new = i64::from(old.wrapping_add(delta));
        let over = if (delta as i32) >= 0 {
            new >= i64::from(base)
        } else {
            new < i64::from(base)
        };
        if over && (ii == 7 || ii == 15) {
            self.cb_wrap
                .set(self.cb_wrap.get() | if ii == 7 { 4 } else { 8 });
        }
    }

    /// `Id = MODIFY(Is, delta)` on SHARC+: the overflow flag belongs to the destination `Id`, not
    /// to `Is`, while the test uses the buffer registers of `Is`. Returns the new index.
    /// - VERIFIED for the register form (ADSP-21571 simulator, group `mod` of `plus_probe_gen1.py`,
    ///   replayed from `plus_probe_cases.txt`): `i7 = modify(i6, m4)` sets CB7S, the firmware forms
    ///   `i4 = modify(i7, m4)` and `i5 = modify(i7, m5)` do not.
    /// - ASSUMED for the immediate form (Type 19, `exec_modify_imm`, which shares this function):
    ///   the probe has `src == dst` only there; the same DAG path computes both forms. Pinned by
    ///   `immediate_modify_to_another_register_flags_the_destination`.
    pub(super) fn modify_to(&mut self, src: usize, dst: usize, delta: u32) -> u32 {
        let saved = self.cb_wrap.get();
        let next = self.modified_always(src, delta);
        if self.sharc_plus && src != dst {
            self.cb_wrap.set(saved);
            if self.l[src] == 0 {
                self.note_cb_length_zero(dst, self.i[src], delta, self.b[src]);
            } else {
                self.note_cb_wrap(dst, self.i[src].wrapping_add(delta), next);
            }
        }
        next
    }

    /// Latches the overflow interrupts and sticky bits of the wraps seen by the last instruction.
    /// On SHARC+ the sticky bit is set in both STKYx and STKYy (VERIFIED, same cases).
    pub(super) fn latch_cb_overflow(&mut self) {
        let wraps = self.cb_wrap.replace(0);
        for (bit, sticky, vector) in [(1, CB7S, CB7I), (2, CB15S, CB15I)] {
            if wraps & (bit | bit << 2) != 0 {
                self.sys.stky[0] |= sticky;
                if self.sharc_plus {
                    self.sys.stky[1] |= sticky;
                }
            }
            if wraps & bit != 0 {
                self.raise_interrupt(vector);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::core_at_zero;
    use super::*;

    /// SHARC+ (ADSP-21571 simulator): `i7 = modify(i7, 4)` with `L7 = 0` sets CB7S in STKYx and
    /// STKYy; a negative step above `B7` and the 21489 model set nothing.
    #[test]
    fn sharc_plus_modify_with_empty_buffer_sets_cb7s_in_both_stky() {
        for (plus, hi, imm, want) in [
            (false, 0u16, 4u16, 0),
            (true, 0, 4, CB7S),
            (true, 0xFFFF, 0xFFFC, 0),
        ] {
            let mut c = core_at_zero(&[0x1607, hi, imm]);
            c.sharc_plus = plus;
            c.i[7] = 0x9_0100;
            assert_eq!(c.step(), Ok(()));
            assert_eq!(c.sys.stky[0] & CB7S, want, "x, plus = {plus} imm {imm:#x}");
            assert_eq!(c.sys.stky[1] & CB7S, want, "y, plus = {plus} imm {imm:#x}");
        }
    }

    /// Boundary of the empty buffer `[B, B + 0)` (ASSUMED equality rule, see
    /// `note_cb_length_zero`).
    #[test]
    fn length_zero_boundary_cases_follow_the_model_rule() {
        let c = core_at_zero(&[0x0001]);
        // (old, delta, base, over): B = 0x100
        for (old, delta, over) in [
            (0xF0u32, 0x10u32, true),               // step >= 0, new == B
            (0xF0, 0x0F, false),                    // step >= 0, new == B - 1
            (0xF0, 0x11, true),                     // step >= 0, new == B + 1
            (0x110, 0x10u32.wrapping_neg(), false), // step < 0, new == B
            (0x110, 0x11u32.wrapping_neg(), true),  // step < 0, new == B - 1
            (0x110, 0x0Fu32.wrapping_neg(), false), // step < 0, new == B + 1
        ] {
            for (ii, bit) in [(7, 4), (15, 8)] {
                c.cb_wrap.set(0);
                c.note_cb_length_zero(ii, old, delta, 0x100);
                assert_eq!(
                    c.cb_wrap.get(),
                    if over { bit } else { 0 },
                    "I{ii} old {old:#x} delta {delta:#x}"
                );
            }
            c.cb_wrap.set(0);
            c.note_cb_length_zero(6, old, delta, 0x100);
            assert_eq!(c.cb_wrap.get(), 0, "only I7 and I15 report");
        }
    }

    /// Type 19 `Id = MODIFY(Is, imm)` with `Id != Is` on SHARC+ (ASSUMED, see `modify_to`): the
    /// overflow belongs to `Id`; `i4 = modify(i7, 4)` sets nothing, `i7 = modify(i3, 4)` sets CB7S.
    #[test]
    fn immediate_modify_to_another_register_flags_the_destination() {
        // top word 0x1600 | (dst ^ src) << 3 | src, then the 32-bit immediate
        for (top, src, dst, want) in [(0x161Fu16, 7, 4, 0), (0x1623, 3, 7, CB7S)] {
            let mut c = core_at_zero(&[top, 0, 4]);
            c.sharc_plus = true;
            (c.i[src], c.l[src], c.b[src]) = (0x9_0100, 0, 0);
            assert_eq!(c.step(), Ok(()));
            assert_eq!(c.i[dst], 0x9_0104, "i{dst} = modify(i{src}, 4)");
            assert_eq!(c.sys.stky[0] & CB7S, want, "x, i{dst} = modify(i{src})");
            assert_eq!(c.sys.stky[1] & CB7S, want, "y, i{dst} = modify(i{src})");
        }
    }

    /// `R0 = DM(Ii, M1)` / `PM(Ii, M9)`, Type 3a (`507e 8000 0000` is `DM(I0, M1) = R0` in the
    /// firmware, ADI): post-modify bit 44, index 43..41, modify 40..38, G bit 32, write bit 31.
    fn load_r0_through(ii: u16) -> [u16; 3] {
        [0x507E | (ii & 7) << 9 | ii >> 3, 0, 0]
    }

    #[test]
    fn bdcst1_load_through_i1_fills_both_register_files_even_in_sisd() {
        let mut c = core_at_zero(&load_r0_through(1));
        c.mode1 = MODE1_BDCST1;
        (c.i[1], c.m[1]) = (0x9_0100, 1);
        c.dm_write(0x9_0100, 0xCAFE).unwrap();
        c.dm_write(0x9_0101, 0xBEEF).unwrap();
        assert!(c.step().is_ok());
        assert_eq!((c.r[0], c.s[0]), (0xCAFE, 0xCAFE), "PEy gets the same word");
        // without the bit only R0 is loaded in SISD mode
        let mut c = core_at_zero(&load_r0_through(1));
        (c.i[1], c.m[1]) = (0x9_0100, 1);
        c.dm_write(0x9_0100, 0xCAFE).unwrap();
        assert!(c.step().is_ok());
        assert_eq!((c.r[0], c.s[0]), (0xCAFE, 0));
    }

    #[test]
    fn bdcst1_applies_to_i1_only_and_bdcst9_to_i9() {
        let mut c = core_at_zero(&load_r0_through(2));
        c.mode1 = MODE1_BDCST1 | MODE1_BDCST9;
        (c.i[2], c.m[1]) = (0x9_0100, 1);
        c.dm_write(0x9_0100, 5).unwrap();
        assert!(c.step().is_ok());
        assert_eq!((c.r[0], c.s[0]), (5, 0), "I2 is not a broadcast index");
        let mut c = core_at_zero(&[0]);
        c.mode1 = MODE1_BDCST9;
        c.r[4] = 8;
        c.broadcast_load(9, 4, false);
        assert_eq!(c.s[4], 8);
        c.broadcast_load(9, 5, true);
        assert_eq!(c.s[5], 0, "stores are not broadcast");
        c.s[6] = 3;
        c.broadcast_load(9, 0x56, false);
        assert_eq!(c.r[6], 3, "an S register load goes to R as well");
        c.broadcast_load(1, 4, false);
        assert_eq!(c.s[4], 8);
    }

    #[test]
    fn circular_wrap_of_i7_sets_cb7s_and_latches_cb7i() {
        let mut c = core_at_zero(&[0x0001]);
        c.mode1 = 1 << 24; // CBUFEN
        (c.i[7], c.l[7], c.b[7]) = (0x103, 4, 0x100);
        assert_eq!(c.modified_by(7, 1), 0x100, "wraps to the base");
        c.latch_cb_overflow();
        assert_eq!(c.read_ureg(0x78) & CB7S, CB7S);
        assert_eq!(c.irq.irptl >> 20 & 1, 1, "CB7I is IRPTL bit 20");
        assert_eq!(c.cb_wrap.get(), 0, "the wrap record is consumed");
    }

    #[test]
    fn no_wrap_no_event_and_i15_has_its_own_bits() {
        let mut c = core_at_zero(&[0x0001]);
        c.mode1 = 1 << 24;
        (c.i[15], c.l[15], c.b[15]) = (0x200, 4, 0x200);
        assert_eq!(c.modified_by(15, 1), 0x201);
        c.latch_cb_overflow();
        assert_eq!(c.read_ureg(0x78) & (CB7S | CB15S), 0, "inside the buffer");
        assert_eq!(
            c.modified_by(15, 0xFFFF_FFFF),
            0x203,
            "below the base wraps"
        );
        c.latch_cb_overflow();
        assert_eq!(c.read_ureg(0x78) & (CB7S | CB15S), CB15S);
        assert_eq!(c.irq.irptl >> 21 & 1, 1, "CB15I is IRPTL bit 21");
        // other index registers do not report
        (c.i[6], c.l[6], c.b[6]) = (0x103, 4, 0x100);
        assert_eq!(c.modified_by(6, 1), 0x100);
        c.sys.stky[0] = 0;
        c.latch_cb_overflow();
        assert_eq!(c.read_ureg(0x78) & (CB7S | CB15S), 0);
    }

    #[test]
    fn linear_addressing_never_overflows() {
        let mut c = core_at_zero(&[0x0001]);
        (c.i[7], c.l[7], c.b[7]) = (0x103, 4, 0x100); // CBUFEN clear
        assert_eq!(c.modified_by(7, 1), 0x104);
        c.latch_cb_overflow();
        assert_eq!(c.read_ureg(0x78) & CB7S, 0);
    }
}
