//! The ARM's own FFS path against a modelled SY/SMP flash (`docs/research/golden-audio.md` s21).
//! Boots the real firmware with a `FlashDevice` behind chips 3 (SY) and 4 (SMP), the real device
//! port stores captured, and no `sample_bind` stand-in. Needs the local images (`NS4_LLE_DIR`);
//! prints `SKIPPED` without them.

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Hook, Machine, Stop};

const MAIN_LOOP: u32 = 0xC00A_0248;
/// "Sample Flash Error / Init fail" branch of the FFS init (VERIFIED by listing at `0xC0247F50`).
const INIT_FAIL: u32 = 0xC024_7F50;
/// SY page table store wrapper's `str`, SMP directory store wrapper's `str` (VERIFIED: message pcs).
const SY_STORE_PC: u32 = 0xC01D_0DA8;
const SMP_STORE_PC: u32 = 0xC022_42B4;
const SY_TABLE: u32 = 0xB2000;
const SMP_TABLE: u32 = 0xB237B;
const SVC_WORDS: std::ops::Range<u32> = 0xB6000..0xB6002;
/// Entries the ARM uploads: one per 0x4000-word page of the SY (8192), one per SMP erase block.
const TABLE_ENTRIES: usize = 8192;
/// First SMP entries are `0x80 + 0x10000 * k`; entry 8080 jumps to the second flash region.
const SMP_LINEAR: usize = 8080;

fn boot() -> Option<Machine> {
    boot_with(|_| {})
}

/// [`boot`] with `setup` run on the SY flash device before the ARM starts.
fn boot_with(setup: impl FnOnce(&mut FlashDevice)) -> Option<Machine> {
    let dir = std::env::var("NS4_LLE_DIR").ok()?;
    let rd = |f: &str| std::fs::read(format!("{dir}/arm/{f}")).ok();
    let mut m = Machine::new();
    m.prepare_system(&rd("bank0_CODE.bin")?, &rd("bank0_SRAM.bin")?)
        .ok()?;
    m.bus.i2c.as_mut()?.load_image(&rd("eeprom-sample.bin")?);
    m.bus.capture_real_ports();
    m.install_dsp_return();
    let r = m.dsp_return.as_mut()?;
    let mut sy = FlashDevice::sy();
    setup(&mut sy);
    r.attach_flash(3, sy);
    r.attach_flash(4, FlashDevice::smp());
    m.add_hook(0xC006_CD60, Hook::GpioReady);
    m.add_hook(INIT_FAIL, Hook::Count);
    let (_, _, stop) = m.boot_system(1_500_000_000, &mut IdleStats::default());
    assert!(matches!(stop, Stop::StopPc), "boot stopped at {stop:?}");
    assert_eq!(m.cpu.pc(), MAIN_LOOP);
    Some(m)
}

#[test]
fn the_arm_boots_against_the_flash_and_uploads_both_tables_itself() {
    let Some(m) = boot() else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    assert!(
        !m.hit_counts.contains_key(&INIT_FAIL),
        "flash init must not fail"
    );
    let sy: Vec<_> = m
        .bus
        .messages
        .iter()
        .filter(|x| x.comm == 3 && (SY_TABLE..SY_TABLE + TABLE_ENTRIES as u32).contains(&x.word1))
        .collect();
    assert_eq!(sy.len(), TABLE_ENTRIES);
    assert!(sy.iter().all(|x| x.pc == SY_STORE_PC));
    assert!(sy
        .iter()
        .enumerate()
        .all(|(k, x)| x.word1 == SY_TABLE + k as u32 && x.word2 == 0x4000 * k as u32));

    let smp: Vec<_> = m
        .bus
        .messages
        .iter()
        .filter(|x| x.comm == 4 && (SMP_TABLE..SMP_TABLE + TABLE_ENTRIES as u32).contains(&x.word1))
        .collect();
    assert_eq!(smp.len(), TABLE_ENTRIES);
    assert!(smp.iter().all(|x| x.pc == SMP_STORE_PC));
    for (k, x) in smp.iter().enumerate() {
        assert_eq!(x.word1, SMP_TABLE + k as u32);
        let lin = 0x80 + 0x1_0000 * k as u32;
        if k < SMP_LINEAR {
            assert_eq!(x.word2, lin, "entry {k}");
        }
    }
    assert_eq!(smp[SMP_LINEAR].word2, 0x3F20_0080);

    // nobody asked the read service for a page, and no pair reached the SY's words
    let dsp = m.dsp_return.as_ref().unwrap();
    assert_eq!(dsp.served, 0, "the read service was never used");
    assert!(!m
        .bus
        .messages
        .iter()
        .any(|x| x.comm == 3 && SVC_WORDS.contains(&x.word1)));
    assert!(!m
        .bus
        .messages
        .iter()
        .any(|x| x.comm == 3 && (0x9240A..=0x9240F).contains(&x.word1)));
}

#[test]
fn the_driver_only_uses_reset_query_and_autoselect_commands_and_scans_block_headers() {
    let Some(m) = boot() else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let dsp = m.dsp_return.as_ref().unwrap();
    for (chip, stride) in [(3u32, 0x8000u32), (4, 0x1_0000)] {
        let d = &dsp.flash[&chip];
        let keys: Vec<u32> = d.cmd_hist.keys().copied().collect();
        assert_eq!(keys, vec![0x55, 0x90, 0x98, 0xAA, 0xF0], "chip {chip}");
        assert!(d.reads[0] > 0, "chip {chip}: array reads");
        // the block-header scan: words 0 and 1 of block n at n * stride
        let a = &d.array_reads;
        assert!(a.len() >= 2);
        assert_eq!(a[0] % stride, 0);
        assert!(a
            .windows(2)
            .take(64)
            .all(|p| p[1] % stride == 0 || p[1] == p[0] + 1));
    }
}

#[test]
fn the_block_scan_reads_words_0_and_1_then_word_0x40_of_8188_of_the_8192_blocks_of_0x8000_words() {
    let Some(m) = boot() else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let reads = &m.dsp_return.as_ref().unwrap().flash[&3].array_reads;
    // pass 1: two halfwords per block, in flash word order over 8192 blocks (0x8000 words each)
    let pass1: Vec<u32> = (0..8192u32)
        .flat_map(|b| [b * 0x8000, b * 0x8000 + 1])
        .collect();
    assert_eq!(&reads[..2 * 8192], &pass1[..]);
    // pass 2: word 0x40 of blocks 0..8188 (the last four blocks are not read)
    let pass2: Vec<u32> = (0..8188u32).map(|b| b * 0x8000 + 0x40).collect();
    assert_eq!(&reads[2 * 8192..], &pass2[..]);
}

/// Headers `(h0, h1)` of blocks (0x8000 words each) written into an erased SY flash.
fn with_headers(blocks: &'static [(u32, u32, u32)]) -> Machine {
    boot_with(|d| {
        for &(b, h0, h1) in blocks {
            d.array.insert(b * 0x8000, h0);
            d.array.insert(b * 0x8000 + 1, h1);
        }
    })
    .expect("boot")
}

fn sy_table(m: &Machine) -> Vec<u32> {
    let mut t = vec![u32::MAX; TABLE_ENTRIES];
    for x in &m.bus.messages {
        if x.comm == 3 && (SY_TABLE..SY_TABLE + TABLE_ENTRIES as u32).contains(&x.word1) {
            t[(x.word1 - SY_TABLE) as usize] = x.word2;
        }
    }
    t
}

#[test]
fn the_uploaded_page_table_is_the_block_order_sorted_by_the_header_key() {
    if std::env::var("NS4_LLE_DIR").is_err() {
        eprintln!("SKIPPED: NS4_LLE_DIR not set");
        return;
    }
    // key = h0 << 16 | h1, ascending; entry k = (k-th block in key order) * 0x4000 (VERIFIED by run)
    let ident = |t: &[u32]| t.iter().enumerate().all(|(k, v)| *v == 0x4000 * k as u32);
    let m = with_headers(&[]);
    assert!(ident(&sy_table(&m)));
    // one live block 1: it sorts before the free blocks, entry 0 names block 1, entry 1 block 0
    let t = sy_table(&with_headers(&[(1, 4, 1)]));
    assert_eq!((t[0], t[1], t[2]), (0x4000, 0, 0x8000));
    // two live blocks: the lower key (h1 1 beats 2) comes first
    let t = sy_table(&with_headers(&[(1, 4, 2), (2, 4, 1)]));
    assert_eq!((t[0], t[1], t[2], t[3]), (0x8000, 0x4000, 0, 0xC000));
    // live blocks in ascending key order along the flash change nothing
    let t = sy_table(&with_headers(&[(0, 4, 1), (1, 4, 2), (2, 4, 3)]));
    assert!(ident(&t));
}
