//! The register forms of [`Core::aot_xfer`]: `MODIFY`, immediate loads, swaps, moves, shift
//! immediates and a lone compute field. None of them accesses data memory.
use super::compute::unimplemented_at;
use super::{Addr, Data, MemXfer};
use crate::core::{Core, Fault};

/// The SIMD twin of a data register: the other element's register (`R` <-> `S`), if `ureg` is one.
pub(super) fn data_twin(ureg: u8) -> Option<u8> {
    if ureg < 16 {
        Some(0x50 | ureg)
    } else {
        (0x50..0x60).contains(&ureg).then_some(ureg & 15)
    }
}

#[allow(dead_code)]
impl Core {
    /// The register-form transfer `m` (any [`Data`] but `Reg` and `Imm`) of the instruction at
    /// `pc`.
    #[inline(always)]
    pub(super) fn aot_xfer_reg(
        &mut self,
        m: &MemXfer,
        pc: u32,
        fast: Option<fn(&mut Core)>,
    ) -> Result<(), Fault> {
        match m.data {
            Data::Modify { dst, src } => {
                if let Some(cop) = m.compute {
                    self.aot_compute_both(cop, pc, fast)?;
                }
                let Addr::PostM(mi) = m.addr else {
                    return Err(unimplemented_at(pc));
                };
                self.i[usize::from(dst)] =
                    self.modify_to(usize::from(src), usize::from(dst), self.m[usize::from(mi)]);
            }
            Data::LoadImm { ureg, value } => {
                self.aot_write_ureg(ureg, value);
                if self.simd() {
                    if let Some(twin) = data_twin(ureg) {
                        self.aot_write_ureg(twin, value);
                    } else if ureg == 0x76 || ureg == 0x78 {
                        self.aot_write_ureg(ureg + 1, value);
                    }
                }
            }
            Data::Swap { r, s } => {
                if let Some(cop) = m.compute {
                    self.aot_compute_both(cop, pc, fast)?;
                }
                self.swap_regs(usize::from(r), usize::from(s));
            }
            Data::Mov { src, dst } => {
                let cap = self.capture_move(src);
                if let Some(cop) = m.compute {
                    self.aot_compute_both(cop, pc, fast)?;
                }
                self.apply_move_if(dst, src, &cap, true, true);
            }
            Data::Shift { op, n, x, ry } => {
                let ok =
                    self.aot_on_both(|c| c.shifter_op(op, usize::from(n), c.r[usize::from(x)], ry));
                return if ok {
                    Ok(())
                } else {
                    Err(unimplemented_at(pc))
                };
            }
            Data::Compute => {
                if let Some(cop) = m.compute {
                    return self.aot_compute_both(cop, pc, fast);
                }
            }
            Data::Reg { .. } | Data::Imm(_) => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::same_as_interpreter;
    use super::*;

    #[test]
    fn an_immediate_load_and_a_swap_equal_the_interpreter() {
        same_as_interpreter(&[0x0f0e, 0x3eb0, 0xf34d], "T17 R14");
        same_as_interpreter(&[0x7a3e, 0x0480, 0x1001], "T5a swap + compute");
    }

    #[test]
    fn a_data_register_has_its_other_element_as_twin_and_system_registers_have_none() {
        assert_eq!(data_twin(3), Some(0x53));
        assert_eq!(data_twin(0x53), Some(3));
        assert_eq!(data_twin(0x60), None);
        assert_eq!(data_twin(0x20), None);
    }

    #[test]
    fn a_modify_without_a_post_modify_address_is_unimplemented() {
        let mut c = crate::core::support::core_at_zero(&[0x0001]);
        let m = MemXfer {
            ii: 0,
            addr: Addr::None,
            data: Data::Modify { dst: 1, src: 0 },
            compute: None,
        };
        assert_eq!(c.aot_xfer_reg(&m, 9, None), Err(unimplemented_at(9)));
    }
}
