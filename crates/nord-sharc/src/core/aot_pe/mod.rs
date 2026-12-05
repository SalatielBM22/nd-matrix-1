//! Register-resident lowering of the hot-block AOT prototype: one processing element's data
//! registers, float extensions, ALU/shifter flags, ASTAT extra bits and pending STKY bits live in
//! a local [`Pe`] for the whole block, so LLVM keeps them in registers and drops the flag stores
//! that a later instruction overwrites. [`Pe::load`] reads the element from [`Core`] once,
//! [`Pe::store`] writes it back and raises the arithmetic-exception interrupts once.
//!
//! Every method mirrors the interpreter glue it replaces (`float_ops.rs`, `fixed_alu.rs`,
//! `shifter.rs`, `multifunction.rs`) and uses the same pure kernels (`float_misc`, the verified
//! `aot_fast` kernels), so results, flags, STKY bits and latched interrupts are identical. That is
//! VERIFIED by `pe_ops_equal_interpreter_ops_on_random_simd_state` and by the real-firmware
//! differential in `docs/research/sharc-aot-hot-block.md`; the op set is what the ORG block
//! `0x125021..=0x1250aa` uses (see [`pe_supports`]).
//!
//! | File | Content |
//! |---|---|
//! | `mod.rs` | [`Pe`], the load/store of an element, [`Pe::exec`], op support tables |
//! | `kern.rs` | the float kernel tier ([`Kern`]) behind `k_add`, `k_mul`, `k_from_int` |
//! | `float_alu.rs` | float ALU, multiplier and multifunction ops |
//! | `fixed.rs` | fixed-point ALU ops |
//! | `shift.rs` | shifter ops |
//! | `support.rs` | test fixture: random ops against the interpreter |
// Only the generated block (`NORD_SHARC_AOT_HOT`) calls these; the stub build leaves them unused.
#![allow(dead_code)]

use super::aot_native::Kern;
use super::decode_cache::ComputeOp;
use super::float::{Mode, MODE1_ALUSAT};
use super::types::Flags;
use super::Core;

mod fixed;
mod float_alu;
mod kern;
mod shift;
#[cfg(test)]
mod support;

use float_alu::float_multi;

/// ASTAT extra bit 10 (AF): the last ALU operation was floating-point.
const AF: u32 = 1 << 10;

/// The six ALU flags `AZ AN AV AC AS AI` of an element.
type AluFlags = (bool, bool, bool, bool, bool, bool);

/// One element (PEx or PEy) of a core, worked on in place: the registers, float extensions, flags
/// and ASTAT extra bits are borrowed from the [`Core`] for the duration of a block or a single
/// kernel, so one compute op does not copy the ~170 bytes of element state in and out (that
/// copy was about half the cost of a lowered op). The pending STKY bits stay local and are
/// raised once through [`Core::aot_pe_end`].
pub(super) struct Pe<'a> {
    y: bool,
    r: &'a mut [u32; 16],
    tag: &'a mut [u32; 16],
    lo: &'a mut [u8; 16],
    f: &'a mut Flags,
    astat: &'a mut u32,
    sticky: u32,
    mode: Mode,
    sat: bool,
    kern: Kern,
    /// `Core::sharc_plus`: the multiplier follows the SHARC+ rule for NaN operands.
    plus: bool,
}

/// Whether [`Pe::exec`] implements `op`.
pub(super) fn pe_supports(op: ComputeOp) -> bool {
    match op {
        ComputeOp::Nop | ComputeOp::FloatMul { .. } => true,
        ComputeOp::Shifter { op, .. } => pe_supports_shift(u64::from(op)),
        ComputeOp::FloatAlu { op, .. } => {
            matches!(
                op,
                0x81 | 0x82
                    | 0x89
                    | 0x8A
                    | 0xA1
                    | 0xA2
                    | 0xB0
                    | 0xC4
                    | 0xC5
                    | 0xC9
                    | 0xD9
                    | 0xDA
                    | 0xE0..=0xE3
            )
        }
        ComputeOp::FixedAlu { op, .. } => {
            matches!(op, 0x01 | 0x02 | 0x0A | 0x21 | 0x22 | 0x29 | 0x40..=0x42 | 0x61..=0x63)
        }
        ComputeOp::Multifunction { c } => float_multi(c).is_some(),
        _ => false,
    }
}

/// Whether [`Pe::shift`] implements the register-form shifter opcode `op`.
pub(super) fn pe_supports_shift(op: u64) -> bool {
    matches!(
        op,
        0x00 | 0x04
            | 0x08
            | 0x20
            | 0x24
            | 0x40
            | 0x44
            | 0x48
            | 0x4C
            | 0x64
            | 0x6C
            | 0xC0
            | 0xC4
            | 0xC8
            | 0xCC
    )
}

impl<'a> Pe<'a> {
    /// Borrows element `y` (false = PEx) of `core`.
    #[inline(always)]
    pub(super) fn load(core: &'a mut Core, y: bool) -> Pe<'a> {
        let (mode, sat) = (Mode::from_mode1(core.mode1), core.mode1 & MODE1_ALUSAT != 0);
        let (r, fx, f) = if y {
            (&mut core.s, &mut core.fx_y, &mut core.flags_y)
        } else {
            (&mut core.r, &mut core.fx, &mut core.flags)
        };
        Pe {
            y,
            r,
            tag: &mut fx.tag,
            lo: &mut fx.lo,
            f,
            astat: &mut core.sys.astat_extra[usize::from(y)],
            sticky: 0,
            mode,
            sat,
            kern: Kern::Exact,
            plus: core.sharc_plus,
        }
    }

    /// The same element with the float kernels `kern` (a constant in generated code, so the
    /// choice folds away).
    #[inline(always)]
    pub(super) fn with_kern(mut self, kern: Kern) -> Pe<'a> {
        self.kern = kern;
        self
    }

    /// The arithmetic-exception bits accumulated so far; pass them to [`Core::aot_pe_end`] once the
    /// element's borrow has ended.
    #[inline(always)]
    pub(super) fn sticky(&self) -> u32 {
        self.sticky
    }

    /// The six ALU flags.
    #[inline(always)]
    fn alu_flags(&self) -> AluFlags {
        (
            self.f.az, self.f.an, self.f.av, self.f.ac, self.f.as_, self.f.ai,
        )
    }

    #[inline(always)]
    fn set_alu_flags(&mut self, v: AluFlags) {
        (
            self.f.az, self.f.an, self.f.av, self.f.ac, self.f.as_, self.f.ai,
        ) = v;
    }

    /// Shifts `greater` into the compare accumulation bits (CACC, ASTAT bits 24..31) of the
    /// compare instructions (`Rx > Ry`, no result register).
    #[inline(always)]
    fn push_cacc(&mut self, greater: bool) {
        *self.astat =
            *self.astat & 0x00FF_FFFF | ((*self.astat >> 24 >> 1) | u32::from(greater) << 7) << 24;
    }

    /// Executes one lowered compute field on this element ([`pe_supports`] gates the ops).
    #[inline(always)]
    pub(super) fn exec(&mut self, op: ComputeOp) {
        match op {
            ComputeOp::Nop => {}
            ComputeOp::FloatAlu { op, n, x, y } => self.float_alu(op, n, x, y),
            ComputeOp::FloatMul { n, x, y } => {
                let o = self.k_mul(self.f40(x), self.f40(y));
                self.mul_result(n, o);
            }
            ComputeOp::FixedAlu { op, n, x, y } => {
                let (rx, ry) = (self.r[usize::from(x)], self.r[usize::from(y)]);
                self.fixed_alu(op, n, rx, ry);
                (*self.astat) &= !AF;
            }
            ComputeOp::Shifter { op, n, x, y } => {
                let ry = self.r[usize::from(y)];
                self.shift(u64::from(op), n, x, ry);
            }
            ComputeOp::Multifunction { c } => {
                if let Some((rm, xm, ym, alu, ra, xa, ya)) = float_multi(c) {
                    self.multi_float(rm, xm, ym, alu, ra, xa, ya);
                }
            }
            _ => {}
        }
    }

    /// `Rn = Rimm` for a data register (`Core::write_ureg`: the float extension is dropped).
    #[inline(always)]
    pub(super) fn load_imm(&mut self, reg: u8, value: u32) {
        let n = usize::from(reg);
        self.r[n] = value;
        self.lo[n] = 0;
    }

    /// Source of `Rdst = Rsrc`: value and float extension.
    #[inline(always)]
    pub(super) fn move_src(&self, src: u8) -> (u32, u32, u8) {
        let n = usize::from(src);
        (self.r[n], self.tag[n], self.lo[n])
    }

    /// Destination of a data-register move (the extension travels with the value).
    #[inline(always)]
    pub(super) fn move_dst(&mut self, dst: u8, m: (u32, u32, u8)) {
        let n = usize::from(dst);
        (self.r[n], self.tag[n], self.lo[n]) = m;
    }
}

impl Core {
    /// Records the block's accumulated arithmetic-exception bits of element `y`: STKY and the
    /// latched `FIXI`/`FLTOI`/`FLTUI`/`FLTII` interrupts, like `note_arith_exception` called
    /// from PEy's swapped view (the writable-bit mask is PEx's).
    #[cold]
    #[inline(never)]
    pub(super) fn aot_note_sticky(&mut self, y: bool, sticky: u32) {
        self.note_arith_exception_in(usize::from(y), 0, sticky);
    }

    /// Ends an in-place [`Pe`] run: raises its accumulated arithmetic-exception bits.
    #[inline(always)]
    pub(super) fn aot_pe_end(&mut self, y: bool, sticky: u32) {
        if sticky != 0 {
            self.aot_note_sticky(y, sticky);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::core_with;

    #[test]
    fn the_op_tables_name_what_exec_implements() {
        assert!(!pe_supports(ComputeOp::Shifter {
            op: 0x80,
            n: 0,
            x: 0,
            y: 0
        }));
        assert!(pe_supports_shift(0xC8) && pe_supports_shift(0x00) && !pe_supports_shift(0x80));
        assert!(pe_supports(ComputeOp::Nop));
        assert!(!pe_supports(ComputeOp::Invalid));
        let fixed = |op| ComputeOp::FixedAlu {
            op,
            n: 0,
            x: 0,
            y: 0,
        };
        assert!(pe_supports(fixed(0x01)) && !pe_supports(fixed(0x03)));
    }

    #[test]
    fn load_moves_and_load_imm_work_on_the_borrowed_element_in_place() {
        let mut c = core_with(&[0x0001]);
        c.s[3] = 7;
        let mut pe = Pe::load(&mut c, true).with_kern(Kern::Exact);
        pe.load_imm(3, 0x1234);
        let m = pe.move_src(3);
        assert_eq!(m, (0x1234, pe.tag[3], 0));
        pe.move_dst(4, m);
        assert_eq!(pe.sticky(), 0);
        assert_eq!((c.s[3], c.s[4], c.r[3]), (0x1234, 0x1234, 0), "PEy only");
    }

    #[test]
    fn a_pending_sticky_bit_is_raised_once_through_the_core() {
        let mut c = core_with(&[0x0001]);
        c.aot_pe_end(false, 0);
        assert_eq!(c.sys.stky, [0, 0], "nothing pending, nothing recorded");
        c.aot_pe_end(true, 1 << 2); // AOS of PEy
        assert!(
            c.sys.stky[1] & (1 << 2) != 0 && c.sys.stky[0] == 0,
            "{:?}",
            c.sys.stky
        );
    }
}
