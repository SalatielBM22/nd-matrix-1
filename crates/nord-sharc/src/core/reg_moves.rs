//! Register-to-register transfers of [`Core`]: the 40-bit extension that travels with a float
//! register move, the capture / apply split that lets a compute in the same instruction read the
//! old registers, conditional moves and the `Dreg <-> CDreg` swaps.
use super::moves::sreg_complement;
use super::Core;

/// The captured source of a register transfer (see [`Core::capture_move`]).
pub(super) struct MoveSrc {
    pub(super) v: u32,
    pub(super) ext: Option<(u32, u8)>,
    comp: u32,
    comp_ext: Option<(u32, u8)>,
}

impl Core {
    /// Extension of the data register (R: code 0..15, S: code 0x50..0x5F) `code`, if it is one.
    fn ext_slot(&self, code: u8) -> Option<(u32, u8)> {
        let n = usize::from(code & 15);
        match code >> 4 {
            0 => Some((self.fx.tag[n], self.fx.lo[n])),
            5 => Some((self.fx_y.tag[n], self.fx_y.lo[n])),
            _ => None,
        }
    }

    fn put_ext_slot(&mut self, code: u8, slot: (u32, u8)) {
        let n = usize::from(code & 15);
        match code >> 4 {
            0 => (self.fx.tag[n], self.fx.lo[n]) = slot,
            5 => (self.fx_y.tag[n], self.fx_y.lo[n]) = slot,
            _ => {}
        }
    }

    /// `Ureg = Ureg` transfer. VERIFIED on the simulator (`docs/research/sharc-round/`,
    /// `sharc-flags/`): a move between data registers, R or S, keeps the 40-bit extension; any other
    /// destination drops it.
    #[cfg(test)]
    pub(super) fn move_ureg(&mut self, dst: u8, src: u8) {
        let cap = self.capture_move(src);
        self.apply_move(dst, src, &cap);
    }

    /// Reads the source of a register transfer: the value, its extension, and the value of the
    /// PEy complement (read together because a compute in the same instruction sees the old
    /// registers).
    pub(super) fn capture_move(&self, src: u8) -> MoveSrc {
        let n = usize::from(src & 15);
        let (comp, comp_ext) = match src >> 4 {
            0 => (self.s[n], self.ext_slot(0x50 | src)),
            5 => (self.r[n], self.ext_slot(src & 15)),
            // VERIFIED (`simd_sysreg_probe.py`, ADSP-21571; STKY also `corefacts_measured.rs` rows
            // `stky.*`): a paired system register brings its complement, whichever is named
            _ => (self.read_ureg(sreg_complement(src).unwrap_or(src)), None),
        };
        MoveSrc {
            v: self.read_ureg(src),
            ext: self.ext_slot(src),
            comp,
            comp_ext,
        }
    }

    /// Writes a captured transfer to `dst`. In SIMD mode the PEy side moves too:
    ///
    /// VERIFIED (`simd_measured.rs`, census diff): `Rn = Rm` also copies `Sm` to `Sn` and `Sn = Rm`
    /// also copies `Sm` to `Rn` (every data register has an opposite-element twin). VERIFIED
    /// (`simd_sysreg_probe.py`, `docs/research/sharc-fx-sim-diff.md`): a paired system register
    /// (USTAT1/2, USTAT3/4, ASTATx/y, STKYx/y) has its complement as twin, so `ASTATx = ASTATy`
    /// swaps them; a source that is neither is broadcast; on SHARC+ (not on the 21489) a move within
    /// the STKY pair leaves the complement with what the named register took.
    #[cfg(test)]
    pub(super) fn apply_move(&mut self, dst: u8, src: u8, cap: &MoveSrc) {
        self.apply_move_if(dst, src, cap, true, true);
    }

    /// [`Core::apply_move`] with a condition per element (VERIFIED, census diff: in SIMD mode
    /// `IF cc Sn = Rm` follows PEy's condition and `IF cc Rn = Rm` PEx's).
    pub(super) fn apply_move_if(
        &mut self,
        dst: u8,
        src: u8,
        cap: &MoveSrc,
        x_ok: bool,
        y_ok: bool,
    ) {
        if x_ok {
            self.write_ureg(dst, cap.v);
            if let (Some(e), true) = (cap.ext, self.ext_slot(dst).is_some()) {
                self.put_ext_slot(dst, e);
            }
        }
        if !self.simd() || !y_ok {
            return;
        }
        let stky = |code: u8| matches!(code, 0x78 | 0x79);
        let twin = match dst >> 4 {
            0 => Some(0x50 | dst),
            5 => Some(dst & 15),
            _ => sreg_complement(dst),
        };
        if let Some(t) = twin {
            // SHARC+ moves within the STKY pair one register after the other: the complement
            // takes what the named register holds by then (VERIFIED, `simd_sysreg_probe.py`)
            let v = if self.sharc_plus && stky(dst) && stky(src) {
                self.read_ureg(dst)
            } else {
                cap.comp
            };
            self.write_ureg(t, v);
            if let (Some(e), true) = (cap.comp_ext, self.ext_slot(t).is_some()) {
                self.put_ext_slot(t, e);
            }
        }
    }

    /// `Rx <-> Sy`: swaps the registers with their extensions (VERIFIED: the extension survives).
    #[cfg(test)]
    pub(super) fn swap_rs(&mut self, r: usize, s: usize) {
        let (er, es) = (self.ext_slot(r as u8), self.ext_slot(0x50 | s as u8));
        std::mem::swap(&mut self.r[r], &mut self.s[s]);
        if let (Some(er), Some(es)) = (er, es) {
            self.put_ext_slot(r as u8, es);
            self.put_ext_slot(0x50 | s as u8, er);
        }
    }

    /// [`Core::swap_each_pe`] with both conditions true (unconditional `Rr <-> Ss`).
    pub(super) fn swap_regs(&mut self, r: usize, s: usize) {
        let (er, es) = (self.ext_slot(r as u8), self.ext_slot(0x50 | s as u8));
        let (rv, sv) = (self.r[r], self.s[s]);
        self.r[r] = sv;
        if let (Some(es), Some(_)) = (es, er) {
            self.put_ext_slot(r as u8, es);
        }
        self.s[s] = rv;
        if let (Some(er), Some(_)) = (er, es) {
            self.put_ext_slot(0x50 | s as u8, er);
        }
    }

    /// `Rx <-> Sy` under the instruction's condition. Both halves read the old values; the write
    /// to `Rx` follows PEx's condition and the write to `Sy` follows PEy's (in scalar mode only
    /// PEx's exists, so the swap is whole or skipped). There is no PEy-side duplicate swap.
    /// VERIFIED: ADSP-21489 simulator, `census_extra_cases.txt` (`IF cc R14 <-> S3` triple
    /// operation, all 32 conditions, 6 states incl. SIMD), census `IF EQ R2 <-> S0`.
    pub(super) fn swap_each_pe(&mut self, d: &super::exec::Decoded, r: usize, s: usize) {
        let (er, es) = (self.ext_slot(r as u8), self.ext_slot(0x50 | s as u8));
        let (rv, sv) = (self.r[r], self.s[s]);
        if d.cond_ok {
            self.r[r] = sv;
            if let (Some(es), Some(_)) = (es, er) {
                self.put_ext_slot(r as u8, es);
            }
        }
        if (self.simd() && d.cond_y) || (!self.simd() && d.cond_ok) {
            self.s[s] = rv;
            if let (Some(er), Some(_)) = (er, es) {
                self.put_ext_slot(0x50 | s as u8, er);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(op: u64, n: u64, x: u64, y: u64) -> u64 {
        (op << 12) | (n << 8) | (x << 4) | y
    }

    fn setf(c: &mut Core, n: usize, v: f32) {
        c.r[n] = v.to_bits();
    }

    #[test]
    fn swaps_and_moves_through_the_s_file_keep_the_extension() {
        // VERIFIED rows: docs/research/sharc-flags/flags_measured.csv, kind `swap`
        const CSV: &str = include_str!("../../../../docs/research/sharc-flags/flags_measured.csv");
        for line in CSV.lines().filter(|l| l.starts_with("swap")) {
            let f: Vec<&str> = line.split(',').collect();
            let hex = |s: &str| u32::from_str_radix(s, 16).unwrap_or(0);
            let mut c = Core::new(&[]);
            c.mode1 = hex(f[1]);
            setf(&mut c, 1, 1.0);
            setf(&mut c, 2, f32::from_bits(0x3080_0000)); // 2^-30
            assert!(c.compute(word(0x81, 5, 1, 2))); // F5 = F1 + F2
            c.swap_rs(5, 2);
            c.swap_rs(5, 2);
            assert!(c.compute(word(0x82, 3, 5, 1)));
            let a = c.r[3];
            c.move_ureg(0x53, 5); // S3 = R5
            c.swap_rs(6, 3); // R6 <-> S3
            assert!(c.compute(word(0x82, 3, 6, 1)));
            let b = c.r[3];
            c.move_ureg(0x53, 5);
            c.move_ureg(9, 0x53); // R9 = S3
            assert!(c.compute(word(0x82, 3, 9, 1)));
            assert_eq!([a, b, c.r[3]], [hex(f[5]), hex(f[6]), hex(f[7])], "{line}");
        }
    }

    #[test]
    fn register_move_keeps_the_extension() {
        let mut c = Core::new(&[]);
        setf(&mut c, 1, 1.0);
        setf(&mut c, 2, f32::from_bits(0x3380_0000));
        assert!(c.compute(word(0x81, 3, 1, 2)));
        c.move_ureg(7, 3); // R7 = R3
        assert_eq!(c.f40(7), c.f40(3));
        assert_eq!(c.f40(7) & 0xFF, 0x80);
        c.move_ureg(0x10, 3); // I0 = R3 is not a data register
        c.move_ureg(7, 0x10); // R7 = I0 has no extension
        assert_eq!(c.f40(7) & 0xFF, 0);
    }

    #[test]
    fn simd_register_moves_carry_the_pey_complement() {
        let mut c = Core::new(&[]);
        c.mode1 = 1 << 21;
        (c.r[1], c.s[1]) = (11, 22);
        c.move_ureg(9, 1); // R9 = R1 also copies S1 to S9
        assert_eq!((c.r[9], c.s[9]), (11, 22));
        c.set_astat(0, 0x400);
        c.set_astat(1, 0x404);
        c.move_ureg(7, 0x76); // R7 = ASTAT: S7 = ASTATy
        assert_eq!((c.r[7], c.s[7]), (0x400, 0x404));
        (c.r[6], c.s[6]) = (0, 0);
        c.set_astat(1, 0xFF);
        c.move_ureg(0x76, 6); // ASTAT = R6 clears ASTATy from S6
        assert_eq!((c.astat(0), c.astat(1)), (0, 0));
    }

    /// MEASURED on the ADSP-21571 simulator (`docs/research/sharc-seq/simd_sysreg_probe.py`): in
    /// SIMD mode the PEy side of a paired system register is its complement, whichever of the two
    /// the instruction names.
    #[test]
    fn simd_moves_of_paired_system_registers_use_the_complement_on_pey() {
        let mut c = Core::new(&[]);
        c.mode1 = 1 << 21;
        (c.r[3], c.s[3]) = (0x11, 0x22);
        c.move_ureg(0x70, 3); // USTAT1 = R3: USTAT2 = S3
        assert_eq!(c.ustat[..2], [0x11, 0x22]);
        c.move_ureg(1, 0x71); // R1 = USTAT2: S1 = USTAT1
        assert_eq!((c.r[1], c.s[1]), (0x22, 0x11));
        c.move_ureg(0x7E, 0x70); // USTAT3 = USTAT1: USTAT4 = USTAT2
        assert_eq!((c.read_ureg(0x7E), c.read_ureg(0x7F)), (0x11, 0x22));
        c.move_ureg(0x77, 3); // ASTATy = R3: ASTATx = S3
        assert_eq!((c.astat(0), c.astat(1)), (0x22, 0x11));
        c.move_ureg(0x76, 0x77); // ASTATx = ASTATy swaps the pair
        assert_eq!((c.astat(0), c.astat(1)), (0x11, 0x22));
        c.i[0] = 0x44;
        c.move_ureg(0x77, 0x10); // ASTATy = I0: both
        assert_eq!((c.astat(0), c.astat(1)), (0x44, 0x44));
    }

    #[test]
    fn simd_moves_within_the_stky_pair_are_sequential_on_sharc_plus() {
        for plus in [true, false] {
            let mut c = Core::new(&[]);
            c.sharc_plus = plus;
            c.mode1 = 1 << 21;
            (c.r[3], c.s[3]) = (0x1, 0x2);
            c.move_ureg(0x78, 3);
            let (x, y) = (c.read_ureg(0x78), c.read_ureg(0x79));
            c.move_ureg(0x78, 0x79); // STKYx = STKYy
            assert_eq!(c.read_ureg(0x79), if plus { y } else { x }, "{plus}");
        }
        // STKYy = STKYx: STKYx also loses bits 19 and 20, which STKYy cannot hold
        let mut c = Core::new(&[]);
        (c.sharc_plus, c.mode1) = (true, 1 << 21);
        (c.r[3], c.s[3]) = (0x18_0001, 0);
        c.move_ureg(0x78, 3);
        c.move_ureg(0x79, 0x78);
        assert_eq!(c.read_ureg(0x78) & 0x18_0000, 0);
    }

    /// The same rule for the immediate, load and store forms.
    #[test]
    fn simd_immediates_loads_and_stores_of_paired_system_registers() {
        let mut c = Core::new(&[]);
        c.mode1 = 1 << 21;
        c.load_imm_ureg(0x77, 0x55); // ASTATy = 0x55
        assert_eq!((c.astat(0), c.astat(1)), (0x55, 0x55));
        (c.ustat[0], c.ustat[1]) = (0xA, 0xB);
        assert_eq!(c.capture(0x71), (0xB, 0xA)); // DM(a) = USTAT2 stores USTAT1 at a + 1
        assert_eq!(c.capture(0x77).1, c.astat(0));
    }
}
