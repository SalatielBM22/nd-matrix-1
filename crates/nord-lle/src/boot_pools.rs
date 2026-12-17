//! `NS4_LLE_BOOT_POOLS=1` (opt-in): the ARM's FX pump constructor reads its stage pool sizes from
//! the DSP boot images instead of skipping the read (`docs/research/lle-boot-slot-counts.md`).
//!
//! The constructor `0xC0227D60` asks the DSP, per pool, for `[chain head + 1]` through the SPI word
//! read at `0xC0228394` and allocates that many free write slots. The harness used to zero the
//! count (`Hook::ZeroR5`), so no pool had a slot and the stage pump skipped every task
//! ([`crate::fx_install_at`] fabricates the slots). Here the words come from the DSP images
//! the engine loads anyway.

use crate::load::{Images, SLOTS};
use nord_arm::machine::pool_dm::PoolDm;
use nord_arm::machine::Machine;
use std::sync::Arc;

/// VERIFIED (disassembly `tools/arm_xref.py dis bank0_CODE.bin 0xC0228394`, v1.66): the `bl
/// 0xC0011B60` of the pool-count read; `r1` = comm, `r2` = DSP address, `r3` = destination.
pub const READ_SITE: u32 = 0xC022_8394;
/// VERIFIED (same listing): the `spi_count_check` address of v1.66, the only image this read
/// site belongs to.
const V166_COUNT_CHECK: u32 = 0xC022_81F0;

/// Whether `NS4_LLE_BOOT_POOLS` is set to anything but `0`.
pub fn enabled() -> bool {
    std::env::var("NS4_LLE_BOOT_POOLS").is_ok_and(|v| v != "0")
}

/// The DSP boot words of every loaded slot, keyed by comm and core.
pub fn pool_dm(images: &Images) -> PoolDm {
    let mut dm = PoolDm::default();
    for (i, bytes) in &images.chips {
        let (comm, core, ..) = SLOTS[*i];
        dm.add(u32::from(comm), u32::from(core), Arc::new(bytes.clone()));
    }
    dm
}

/// Installs the served pool counts on a machine before its boot. Returns whether it did: only the
/// v1.66 image with a `bl` at [`READ_SITE`] qualifies, any other image boots as before.
pub fn install(m: &mut Machine, dm: PoolDm) -> bool {
    let bl = m.read32(READ_SITE) >> 24 == 0xEB;
    if m.layout.spi_count_check != V166_COUNT_CHECK || !bl {
        return false;
    }
    m.serve_pool_counts(READ_SITE, dm);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_that_is_not_v166_is_left_alone() {
        let mut m = Machine::new();
        assert!(!install(&mut m, PoolDm::default()));
        assert!(m.pool_dm.is_none());
    }

    #[test]
    fn a_v166_layout_with_a_bl_at_the_site_gets_the_hook() {
        let mut m = Machine::new();
        m.layout.spi_count_check = V166_COUNT_CHECK;
        m.bus.mem.map(READ_SITE & !0xFFF, 0x2000);
        m.write32(READ_SITE, 0xEB00_0000);
        assert!(install(&mut m, PoolDm::default()));
        assert!(m.has_hook(READ_SITE) && m.pool_dm.is_some());
    }

    #[test]
    fn the_words_of_each_loaded_slot_are_keyed_by_comm_and_core() {
        let mut b = vec![0u8; 0x100];
        b[0x24..0x28].copy_from_slice(&7u32.to_le_bytes());
        let images = Images {
            arm: None,
            chips: vec![(0, b)], // SLOTS[0] = PNO core 1 (comm 1)
            missing: vec![],
        };
        let mut dm = pool_dm(&images);
        assert_eq!(dm.word(1, 0x2800_0024), 7);
    }
}
