//! Reference layouts of the OS versions analysed by hand, keyed by the `bank0_CODE.bin` hash.
//!
//! These tables are no longer how an image is read: [`Layout::resolve`] discovers the addresses
//! with the anchors of `anchors.txt` (`discover.rs`). The tables remain for three jobs:
//!
//! 1. the cross-check (a known image whose discovered layout differs from its table is an error,
//!    `LayoutError::Disagrees`);
//! 2. the per-version fallback for a field the anchors cannot find in a known image;
//! 3. the default of a `Machine` that has no image (synthetic tests).
//!
//! Provenance (all values; the harness has no other source of them):
//! - `V166`: EMPIRICAL. The addresses of `tools/arm_emu.py`, `arm_boot.py`, `arm_boot_full.py`,
//!   `arm_steady.py`, `arm_panel.py` and `arm_dsp_return.py` (found by disassembly and runs in
//!   the Unicorn harness). Check: `arm-lle-bench` boots the v1.66 image to `main_loop`
//!   (232,822,686 virtual instructions with the legacy poll breaker, `NS4_POLL_BREAKER=legacy`; 232,622,687 per-address, D270) with 25 null calls, and discovery from `anchors.txt`
//!   returns every one of these addresses (`arm-layout show`, `docs/research/arm-layout-discovery.md`).
//! - `V168`: EMPIRICAL. Derived from `V166` with `tools/fw_addr_map.py`. Check: `arm-lle-bench`
//!   boots the v1.68 image to `main_loop` (232,822,685 virtual instructions), and discovery from
//!   `anchors.txt` returns every address (same document).
//! - `image_hash`: VERIFIED, `fnv1a64` of the unpacked `bank0_CODE.bin` (`arm-layout show`).

use super::Layout;

impl Layout {
    /// OS v1.66 (the version analysed first; the harness default).
    pub const V166: Layout = Layout {
        version: 166,
        image_len: 5_499_504,
        image_hash: 0xfdf2_94f7_08de_52ef,
        flow_control: 0xC006_CA48,
        port_object_ptr: 0xC055_B150,
        comm_table: 0xC053_F8A4,
        operator_new: 0xC025_D56C,
        mmu_enable_mcr: 0xC002_4624,
        dsp_download: 0xC024_1C58,
        spi_download_block: 0xC024_0548,
        logger: 0xC008_0314,
        board_config_query: 0xC024_BF70,
        event_insert: 0xC001_B67C,
        text_measure: 0xC001_B9D0,
        spi_transfer: 0xC006_6E64,
        spi_count_check: 0xC022_81F0,
        init_array: [0xC000_02A4, 0xC024_D1A0, 0xC024_DC64, 0xC025_DBBC],
        app_thunk: 0xC025_D524,
        main_loop: 0xC00A_0248,
        irq_table: 0xC055_F674,
        spi_read4: 0xC001_19A4,
        spi_read2: 0xC001_17E8,
        detect_range: (0xC024_D648, 0xC024_D710),
        wait_loop: (0xC007_5D38, 0xC007_5D50),
        board_attach: 0xC024_DB74,
        file_read: 0xC009_4EA0,
        dir_lookup: 0xC009_6264,
        sound_loader: 0xC00C_0444,
        sound_select: 0xC00A_AA58,
        gpio_poll_pc: 0xC006_CD60,
        status_poll_pc: 0xC00B_658C,
        sound_manager_vtable: 0xC02B_06D0,
    };

    /// OS v1.68 (EMPIRICAL, see the module doc).
    pub const V168: Layout = Layout {
        version: 168,
        image_len: 5_500_432,
        image_hash: 0xd920_a0f6_5881_8463,
        flow_control: 0xC006_CA94,
        port_object_ptr: 0xC055_B4F0,
        comm_table: 0xC053_FC44,
        operator_new: 0xC025_D8D4,
        mmu_enable_mcr: 0xC002_4694,
        dsp_download: 0xC024_1FC0,
        spi_download_block: 0xC024_08B0,
        logger: 0xC008_0368,
        board_config_query: 0xC024_C2D8,
        event_insert: 0xC001_B6EC,
        text_measure: 0xC001_BA40,
        spi_transfer: 0xC006_6EB0,
        spi_count_check: 0xC022_8570,
        init_array: [0xC000_02A4, 0xC024_D508, 0xC024_DFCC, 0xC025_DF24],
        app_thunk: 0xC025_D88C,
        main_loop: 0xC00A_029C,
        irq_table: 0xC055_FA14,
        spi_read4: 0xC001_1A10,
        spi_read2: 0xC001_1854,
        detect_range: (0xC024_D9B0, 0xC024_DA78),
        wait_loop: (0xC007_5D8C, 0xC007_5DA4),
        board_attach: 0xC024_DEDC,
        file_read: 0xC009_4EF4,
        dir_lookup: 0xC009_62B8,
        sound_loader: 0xC00C_0498,
        sound_select: 0xC00A_AAAC,
        gpio_poll_pc: 0xC006_CDAC,
        status_poll_pc: 0xC00B_65E0,
        sound_manager_vtable: 0xC02B_0A38,
    };

    /// Every known layout.
    pub const KNOWN: [Layout; 2] = [Self::V166, Self::V168];

    /// The known layout of the image with this hash, if any.
    pub fn by_hash(hash: u64) -> Option<Layout> {
        Self::KNOWN.into_iter().find(|l| l.image_hash == hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_hash_picks_the_layout_of_the_image() {
        assert_eq!(
            Layout::by_hash(Layout::V166.image_hash).unwrap().version,
            166
        );
        assert_eq!(
            Layout::by_hash(Layout::V168.image_hash).unwrap().version,
            168
        );
        assert!(Layout::by_hash(0).is_none());
    }

    #[test]
    fn known_layouts_have_distinct_lengths_hashes_and_versions() {
        let k = Layout::KNOWN;
        assert_ne!(k[0].image_len, k[1].image_len);
        assert_ne!(k[0].image_hash, k[1].image_hash);
        assert_ne!(k[0].version, k[1].version);
    }

    #[test]
    fn every_address_is_inside_the_image_or_its_bss() {
        for l in Layout::KNOWN {
            for a in [
                l.flow_control,
                l.app_thunk,
                l.main_loop,
                l.irq_table,
                l.comm_table,
            ] {
                assert!((0xC000_0000..0xC060_0000).contains(&a), "{a:#x}");
            }
            assert!(l.detect_range.0 < l.detect_range.1);
            assert!(l.wait_loop.0 < l.wait_loop.1);
        }
    }
}
