//! Boot-time DSP data-memory words for the FX stage pool constructor (opt-in).
//!
//! The pump constructor `0xC0227D60` reads, for each stage pool, one word of DSP data memory at
//! the address after the chain head (`[head + 1]`): the number of stage rows the DSP chain holds.
//! It calls the SPI word read `0xC0011B60` at `0xC0228394` and allocates that many free slots
//! (`0xC02281F0..0xC0228240`). [`Hook::PoolRead`](super::Hook::PoolRead) answers the call from the
//! DSP boot images instead, which is what the DSP holds before it runs.

use super::Machine;
use std::collections::HashMap;
use std::sync::Arc;

/// Initial DSP data memory per `(comm, core)`; the byte offset of a word is `address & 0x7F_FFFF`
/// (the ARM's `0x28000000 + 4 * DM word` view, bit 23 = core 2).
#[derive(Clone, Debug, Default)]
pub struct PoolDm {
    images: HashMap<(u32, u32), Arc<Vec<u8>>>,
    /// Reads answered from an image.
    pub served: u64,
    /// Reads whose chip or core had no image (answered 0).
    pub missed: u64,
}

impl PoolDm {
    /// Adds the flat SRAM image of `(comm, core)`.
    pub fn add(&mut self, comm: u32, core: u32, image: Arc<Vec<u8>>) {
        self.images.insert((comm, core), image);
    }

    /// The word the DSP holds at the ARM address `address` of chip `comm` (0 when unknown).
    pub fn word(&mut self, comm: u32, address: u32) -> u32 {
        let core = if address & 0x80_0000 != 0 { 2 } else { 1 };
        let off = (address & 0x7F_FFFF) as usize;
        match self
            .images
            .get(&(comm, core))
            .and_then(|b| b.get(off..off + 4))
        {
            Some(w) => {
                self.served += 1;
                u32::from_le_bytes([w[0], w[1], w[2], w[3]])
            }
            None => {
                self.missed += 1;
                0
            }
        }
    }
}

impl Machine {
    /// The pool-count read at the hooked `bl`: `r1` = comm, `r2` = DSP address, `r3` = where the
    /// word goes. Stores it, sets `r0 = 0` and steps over the call. Without images it runs the
    /// call as the firmware has it.
    pub(crate) fn pool_read(&mut self) -> bool {
        let Some(mut dm) = self.pool_dm.take() else {
            return false;
        };
        let (comm, address, dst) = (self.cpu.r[1], self.cpu.r[2], self.cpu.r[3]);
        let w = dm.word(comm, address);
        self.pool_dm = Some(dm);
        self.write32(dst, w);
        self.cpu.r[0] = 0;
        self.cpu.r[15] = self.cpu.r[15].wrapping_add(4);
        true
    }

    /// Opt-in: serve the pool-count reads at `site` from `dm` and stop zeroing `r5` at the
    /// firmware's own `spi_count_check`, so the constructor allocates the slots the DSP reports.
    pub fn serve_pool_counts(&mut self, site: u32, dm: PoolDm) {
        self.pool_dm = Some(dm);
        let skip = self.layout.spi_count_check;
        self.remove_hook(skip);
        self.add_hook(site, super::Hook::PoolRead);
    }

    /// Removes the hook at `addr`; the flagged address then runs its own code.
    pub fn remove_hook(&mut self, addr: u32) -> Option<super::Hook> {
        self.hooks.remove(&addr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Hook;

    fn image(words: &[(usize, u32)]) -> Arc<Vec<u8>> {
        let mut b = vec![0u8; 0x1000];
        for &(o, w) in words {
            b[o..o + 4].copy_from_slice(&w.to_le_bytes());
        }
        Arc::new(b)
    }

    #[test]
    fn a_word_is_read_by_offset_and_core_bit() {
        let mut d = PoolDm::default();
        d.add(1, 1, image(&[(0x24, 7)]));
        d.add(1, 2, image(&[(0x24, 9)]));
        assert_eq!(d.word(1, 0x2800_0024), 7);
        assert_eq!(d.word(1, 0x2880_0024), 9);
        assert_eq!(d.word(0, 0x2800_0024), 0, "no image: 0");
        assert_eq!((d.served, d.missed), (2, 1));
    }

    #[test]
    fn the_hooked_call_stores_the_word_and_steps_over_the_bl() {
        let mut m = Machine::new();
        let mut d = PoolDm::default();
        d.add(1, 1, image(&[(0x24, 7)]));
        m.serve_pool_counts(0xC000_0000, d);
        m.bus.mem.map(0x9000_0000, 0x1000);
        m.write32(0x9000_0100, 0xFFFF);
        m.cpu.r[..4].copy_from_slice(&[0x55, 1, 0x2800_0024, 0x9000_0100]);
        m.cpu.r[15] = 0xC000_0000;
        assert!(m.run_hook(0xC000_0000));
        assert_eq!(m.read32(0x9000_0100), 7);
        assert_eq!((m.cpu.r[0], m.cpu.r[15]), (0, 0xC000_0004));
    }

    #[test]
    fn without_images_the_call_runs_unchanged() {
        let mut m = Machine::new();
        m.add_hook(0xC000_0000, Hook::PoolRead);
        assert!(!m.run_hook(0xC000_0000));
    }

    #[test]
    fn serving_counts_drops_the_zero_r5_hook() {
        let mut m = Machine::new();
        let skip = m.layout.spi_count_check;
        m.add_hook(skip, Hook::ZeroR5);
        m.serve_pool_counts(0xC000_0000, PoolDm::default());
        assert!(!m.has_hook(skip));
        assert!(m.has_hook(0xC000_0000));
    }
}
