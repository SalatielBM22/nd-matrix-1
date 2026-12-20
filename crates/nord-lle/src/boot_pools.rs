//! `NS4_LLE_BOOT_POOLS=1` (opt-in): the ARM's FX pump constructor reads its stage pool sizes and
//! the FX unit constructor reads its reverb delay-line lengths from the DSP boot images instead of
//! skipping or zeroing the reads (`docs/research/lle-boot-slot-counts.md`,
//! `docs/research/lle-program-reverb.md`).
//!
//! The pump constructor `0xC0227D60` asks the DSP, per pool, for `[chain head + 1]` through the SPI
//! word read at `0xC0228394` and allocates that many free write slots. The harness used to zero the
//! count (`Hook::ZeroR5`), so no pool had a slot and the stage pump skipped every task
//! ([`crate::fx_install_at`] fabricates the slots). The FX unit constructor `0xC01155EC` also reads
//! the two per-row reverb line-length words through the same `bl 0xC0011B60` helper at
//! `0xC011738C` (`[base + 0x24]` -> `[obj + 0x34]`) and `0xC0117770` (`[base + 0x48]` ->
//! `[obj + 0x38]`, shifted `<< 1` at `0xC0117488`). Here the words come from the DSP images the
//! engine loads anyway.

use crate::load::{Images, SLOTS};
use nord_arm::machine::pool_dm::PoolDm;
use nord_arm::machine::{Hook, Machine};
use std::sync::Arc;

/// VERIFIED (disassembly `tools/arm_xref.py dis bank0_CODE.bin 0xC0228394`, v1.66): the `bl
/// 0xC0011B60` of the pool-count read; `r1` = comm, `r2` = DSP address, `r3` = destination.
pub const READ_SITE: u32 = 0xC022_8394;
/// VERIFIED (`uv run --with capstone python tools/arm_xref.py dis target/fw_unpacked/bank0_CODE.bin
/// 0xC0117380 0xC0117398`, `0xC0117764 0xC011777C`, and `0xC0117480 0xC0117494` on v1.66;
/// `docs/research/lle-program-reverb.md` s6): the two path-2 `bl 0xC0011B60` boot-time reverb
/// line-length read sites inside the FX unit constructor `0xC01155EC` (`r1` = comm, `r2` = DSP
/// address, `r3` = destination):
/// - `0xC011738C` reads `[base + 0x24]` for `[obj + 0x34]`;
/// - `0xC0117770` reads `[base + 0x48]` for `[obj + 0x38]` (shifted `<< 1` at `0xC0117488`).
pub const REVERB_LEN_READ_SITES: [u32; 2] = [0xC011_738C, 0xC011_7770];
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

/// Installs the served pool counts and reverb line-length reads on a machine before its boot.
/// Returns whether it did: only the v1.66 image with a `bl` at [`READ_SITE`] qualifies, any other
/// image boots as before. Each site in [`REVERB_LEN_READ_SITES`] is hooked when it holds a `bl`.
pub fn install(m: &mut Machine, dm: PoolDm) -> bool {
    let bl = |m: &mut Machine, addr: u32| m.read32(addr) >> 24 == 0xEB;
    if m.layout.spi_count_check != V166_COUNT_CHECK || !bl(m, READ_SITE) {
        return false;
    }
    m.serve_pool_counts(READ_SITE, dm);
    for site in REVERB_LEN_READ_SITES {
        if bl(m, site) {
            m.add_hook(site, Hook::PoolRead);
        }
    }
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

    #[test]
    fn v166_reverb_line_length_sites_get_pool_read_hooks() {
        let mut m = Machine::new();
        m.layout.spi_count_check = V166_COUNT_CHECK;
        for addr in [
            READ_SITE,
            REVERB_LEN_READ_SITES[0],
            REVERB_LEN_READ_SITES[1],
        ] {
            m.bus.mem.map(addr & !0xFFF, 0x2000);
            m.write32(addr, 0xEB00_0000);
        }
        assert!(install(&mut m, PoolDm::default()));
        for site in REVERB_LEN_READ_SITES {
            assert!(m.has_hook(site), "missing Hook::PoolRead at {site:#x}");
        }
    }

    #[test]
    fn reverb_line_length_read_serves_boot_words_for_0x34_and_0x38() {
        // Synthetic FX core 1 (comm 0) image with the two boot-time line-length words.
        let mut fx1 = vec![0u8; 0x31_0000];
        let base = 0x30_6B20usize;
        fx1[base + 0x24..base + 0x28].copy_from_slice(&0x0C44u32.to_le_bytes());
        fx1[base + 0x48..base + 0x4C].copy_from_slice(&0x5000u32.to_le_bytes());
        let mut dm = PoolDm::default();
        dm.add(0, 1, Arc::new(fx1));

        let mut m = Machine::new();
        m.layout.spi_count_check = V166_COUNT_CHECK;
        for addr in [
            READ_SITE,
            REVERB_LEN_READ_SITES[0],
            REVERB_LEN_READ_SITES[1],
        ] {
            m.bus.mem.map(addr & !0xFFF, 0x2000);
            m.write32(addr, 0xEB00_0000);
        }
        assert!(install(&mut m, dm));

        let dst = 0x9000_0100;
        m.bus.mem.map(0x9000_0000, 0x1000);
        // Simulate `bl 0xC0011B60` at both sites: r1=comm(0), r2=DSP byte address, r3=dst.
        for (site, addr, expect) in [
            (REVERB_LEN_READ_SITES[0], 0x2830_6B44u32, 0x0C44u32),
            (REVERB_LEN_READ_SITES[1], 0x2830_6B68u32, 0x5000u32),
        ] {
            m.write32(dst, 0xDEAD_BEEF);
            m.cpu.r[..4].copy_from_slice(&[0, 0, addr, dst]);
            m.cpu.r[15] = site;
            assert!(m.has_hook(site), "missing hook at {site:#x}");
            let (n, _) = m.run(1, site + 4, None);
            assert_eq!(n, 0, "hook steps over bl without executing an instruction");
            assert_eq!(m.read32(dst), expect);
            assert_eq!((m.cpu.r[0], m.cpu.r[15]), (0, site + 4));
        }
    }

    #[test]
    fn reverb_site_without_a_bl_is_not_hooked() {
        let mut m = Machine::new();
        m.layout.spi_count_check = V166_COUNT_CHECK;
        m.bus.mem.map(READ_SITE & !0xFFF, 0x2000);
        m.write32(READ_SITE, 0xEB00_0000);
        m.bus.mem.map(REVERB_LEN_READ_SITES[0] & !0xFFF, 0x2000);
        m.write32(REVERB_LEN_READ_SITES[0], 0xE1A0_0000); // mov r0, r0 (not bl)
        assert!(install(&mut m, PoolDm::default()));
        assert!(m.has_hook(READ_SITE));
        assert!(!m.has_hook(REVERB_LEN_READ_SITES[0]));
        assert!(!m.has_hook(REVERB_LEN_READ_SITES[1]));
    }
}
