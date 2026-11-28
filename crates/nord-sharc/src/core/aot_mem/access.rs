//! The data-word access of lowered transfers: internal SRAM directly, everything else through
//! the interpreter's [`Core::dm_read`] / [`Core::dm_write`].
use super::{SRAM_LO, SRAM_N};
use crate::core::Core;

#[allow(dead_code)]
impl Core {
    /// Reads a data word; internal SRAM directly, anything else through [`Core::dm_read`].
    #[inline(always)]
    pub(super) fn aot_rd(&mut self, addr: u32) -> Result<u32, u32> {
        if addr.wrapping_sub(SRAM_LO) < SRAM_N {
            let o = addr as usize * 4;
            let b = &self.sram[o..o + 4];
            Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        } else {
            self.dm_read(addr)
        }
    }

    /// Writes a data word; internal SRAM directly (the decode cache is invalidated only when the
    /// word is inside the extent of cached code), anything else through [`Core::dm_write`].
    #[inline(always)]
    pub(super) fn aot_wr(&mut self, addr: u32, v: u32) -> Result<(), u32> {
        if addr.wrapping_sub(SRAM_LO) < SRAM_N {
            let o = addr as usize * 4;
            self.sram[o..o + 4].copy_from_slice(&v.to_le_bytes());
            if addr >= self.sram_code_nw_lo && addr <= self.sram_code_nw_hi {
                self.invalidate_sram_cache(addr.wrapping_mul(2), 2);
            }
            Ok(())
        } else {
            self.aot_slow = true;
            self.dm_write(addr, v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::support::core_at_zero;

    #[test]
    fn only_a_store_outside_the_sram_raises_the_slow_flag() {
        let mut c = core_at_zero(&[0x0001]);
        c.aot_wr(0x9_1000, 5).unwrap();
        assert!(!c.aot_slow, "internal SRAM store");
        c.aot_wr(0x3_E018, 7).unwrap();
        assert!(c.aot_slow, "IOP store");
    }

    #[test]
    fn an_sram_word_reads_back_what_was_written_and_matches_the_interpreter_read() {
        let mut c = core_at_zero(&[0x0001]);
        c.aot_wr(0x9_1234, 0xDEAD_BEEF).unwrap();
        assert_eq!(c.aot_rd(0x9_1234), Ok(0xDEAD_BEEF));
        assert_eq!(c.dm_read(0x9_1234), Ok(0xDEAD_BEEF));
    }
}
