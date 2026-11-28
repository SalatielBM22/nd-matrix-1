//! The compute field of a lowered transfer, and the helpers the transfer forms share: run an op
//! on both elements of a SIMD pair, and the fault of a form the AOT cannot execute.
use super::super::aot_native::Kern;
use super::super::aot_pe::Pe;
use super::super::aot_prof::{aot_prof_on, prof_compute, tsc};
use super::super::decode_cache::ComputeOp;
use crate::core::{Core, Fault};

/// The fault of an instruction the lowered form does not implement (`Fault::Unimplemented` at
/// `pc`, no parcels).
pub(super) fn unimplemented_at(pc: u32) -> Fault {
    Fault::Unimplemented {
        pc,
        parcels: [0; 3],
    }
}

#[allow(dead_code)]
impl Core {
    /// Runs `f` on PEx and, in SIMD mode, on PEy (swapped in for the call); `true` when every
    /// run succeeded. Both runs always happen.
    #[inline(always)]
    pub(super) fn aot_on_both(&mut self, mut f: impl FnMut(&mut Core) -> bool) -> bool {
        let ok_x = f(self);
        let mut ok_y = true;
        if self.simd() {
            self.swap_pe();
            ok_y = f(self);
            self.swap_pe();
        }
        ok_x && ok_y
    }

    /// Runs the compute field on each element (conditions already known true). `fast` is the
    /// generated out-of-line kernel of this very op (a [`Pe`] run for both elements, one function
    /// per distinct op so the compile stays small); without it the interpreter runs the op.
    #[inline(always)]
    pub(super) fn aot_compute_both(
        &mut self,
        cop: ComputeOp,
        pc: u32,
        fast: Option<fn(&mut Core)>,
    ) -> Result<(), Fault> {
        let t = aot_prof_on().then(tsc);
        let r = if let Some(f) = fast {
            f(self);
            Ok(())
        } else {
            self.aot_compute_slow(cop, pc)
        };
        if let Some(t) = t {
            prof_compute(fast.is_some(), tsc() - t);
        }
        r
    }

    #[inline(never)]
    fn aot_compute_slow(&mut self, cop: ComputeOp, pc: u32) -> Result<(), Fault> {
        if self.aot_on_both(|c| c.exec_compute_op(cop)) {
            Ok(())
        } else {
            Err(unimplemented_at(pc))
        }
    }

    /// Both elements of `cop` on [`Pe`] state with the tier `kern` (what a generated `kN` does).
    #[inline(always)]
    pub(in crate::core) fn aot_pe_both(&mut self, cop: ComputeOp, kern: Kern) {
        let simd = self.simd();
        let mut pe = Pe::load(self, false).with_kern(kern);
        pe.exec(cop);
        let st = pe.sticky();
        self.aot_pe_end(false, st);
        if simd {
            let mut pe = Pe::load(self, true).with_kern(kern);
            pe.exec(cop);
            let st = pe.sticky();
            self.aot_pe_end(true, st);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::support::core_at_zero;
    use super::*;

    #[test]
    fn an_invalid_compute_field_is_an_unimplemented_fault_at_the_pc() {
        let mut c = core_at_zero(&[0x0001]);
        assert_eq!(
            c.aot_compute_both(ComputeOp::Invalid, 7, None),
            Err(unimplemented_at(7))
        );
        assert_eq!(c.aot_compute_both(ComputeOp::Nop, 7, None), Ok(()));
    }

    #[test]
    fn the_pe_kernel_and_the_interpreter_agree_on_both_elements() {
        let cop = ComputeOp::FloatAlu {
            op: 0x81,
            n: 0,
            x: 1,
            y: 2,
        };
        let (mut a, mut b) = (core_at_zero(&[0x0001]), core_at_zero(&[0x0001]));
        for c in [&mut a, &mut b] {
            c.mode1 |= 1 << 21; // SIMD
            (c.r[1], c.r[2]) = (0x3f80_0000, 0x4000_0000); // 1.0, 2.0
            (c.s[1], c.s[2]) = (0x4040_0000, 0xc000_0000); // 3.0, -2.0
        }
        a.aot_compute_both(cop, 0, None).unwrap();
        b.aot_pe_both(cop, Kern::Exact);
        assert_eq!(a.state_mismatch(&b), None);
        assert_eq!((a.r[0], a.s[0]), (0x4040_0000, 0x3f80_0000), "1+2, 3-2");
    }

    #[test]
    fn aot_on_both_runs_the_second_element_only_in_simd_mode() {
        let mut c = core_at_zero(&[0x0001]);
        let mut runs = 0;
        assert!(c.aot_on_both(|_| {
            runs += 1;
            true
        }));
        assert_eq!(runs, 1, "scalar: PEx only");
        c.mode1 |= 1 << 21;
        assert!(!c.aot_on_both(|_| {
            runs += 1;
            false
        }));
        assert_eq!(
            runs, 3,
            "SIMD: both runs happen even when the first one fails"
        );
    }
}
