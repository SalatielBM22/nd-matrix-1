//! [`Core::aot_xfer`]: execution of a lowered transfer. The register forms are in `regform.rs`;
//! this file has the dispatch and the data-memory forms (address formation, load, store and
//! the SIMD second word).
use super::{Addr, Data, MemXfer};
use crate::core::{Core, Fault};

#[allow(dead_code)]
impl Core {
    /// Executes the lowered transfer `m` of the instruction at `pc` (the pc is only for faults).
    #[inline(always)]
    pub(in crate::core) fn aot_xfer(
        &mut self,
        m: &MemXfer,
        pc: u32,
        fast: Option<fn(&mut Core)>,
    ) -> Result<(), Fault> {
        match m.data {
            Data::Reg { .. } | Data::Imm(_) => self.aot_xfer_mem(m, pc, fast),
            _ => self.aot_xfer_reg(m, pc, fast),
        }
    }

    /// A load or store (`Data::Reg`, `Data::Imm`) through the address of `m`.
    #[inline(always)]
    fn aot_xfer_mem(
        &mut self,
        m: &MemXfer,
        pc: u32,
        fast: Option<fn(&mut Core)>,
    ) -> Result<(), Fault> {
        let bad = |address| Fault::BadAddress { pc, address };
        let ii = usize::from(m.ii);
        let (addr, update) = match m.addr {
            Addr::None => return Ok(()),
            Addr::Direct(a) => (a, None),
            Addr::PostM(mi) => (
                self.dag_out(ii, self.i[ii]),
                Some(self.modified(ii, usize::from(mi))),
            ),
            Addr::PreM(mi) => (
                self.dag_out(ii, self.i[ii].wrapping_add(self.m[usize::from(mi)])),
                None,
            ),
            Addr::PostImm(d) => (self.dag_out(ii, self.i[ii]), Some(self.modified_by(ii, d))),
            Addr::PreImm(d) => (self.dag_out(ii, self.i[ii].wrapping_add(d)), None),
        };
        match m.data {
            Data::Imm(v) => {
                self.aot_wr(addr, v).map_err(bad)?;
                if self.simd() {
                    self.aot_wr(addr.wrapping_add(1), v).map_err(bad)?;
                }
            }
            Data::Reg { ureg, write } => {
                let captured = if write { self.capture(ureg) } else { (0, 0) };
                if let Some(cop) = m.compute {
                    self.aot_compute_both(cop, pc, fast)?;
                }
                let simd = self.simd();
                if write {
                    self.aot_wr(addr, captured.0).map_err(bad)?;
                    if simd {
                        self.aot_wr(addr.wrapping_add(1), captured.1).map_err(bad)?;
                    }
                } else {
                    let v = self.aot_rd(addr).map_err(bad)?;
                    self.aot_write_ureg(ureg, v);
                    if let Some(twin) = simd.then(|| super::regform::data_twin(ureg)).flatten() {
                        let v = self.aot_rd(addr.wrapping_add(1)).map_err(bad)?;
                        self.aot_write_ureg(twin, v);
                    }
                }
                if !matches!(m.addr, Addr::Direct(_)) {
                    self.broadcast_load(ii, ureg, write);
                }
            }
            _ => {}
        }
        if let Some(u) = update {
            self.i[ii] = u;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::same_as_interpreter;
    use super::*;

    #[test]
    fn a_load_and_a_store_equal_the_interpreter() {
        let p = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4); // R0 = DM(I2, M2) (type 3c)
        same_as_interpreter(&[p], "T3c load");
        same_as_interpreter(&[p | 0x20], "T3c store");
    }

    #[test]
    fn a_form_without_an_address_does_nothing() {
        let mut c = crate::core::support::core_at_zero(&[0x0001]);
        let before = c.i;
        let m = MemXfer {
            ii: 0,
            addr: Addr::None,
            data: Data::Imm(3),
            compute: None,
        };
        assert_eq!(c.aot_xfer(&m, 0, None), Ok(()));
        assert_eq!(c.i, before);
    }
}
