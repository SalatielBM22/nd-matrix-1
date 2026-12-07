//! A file laid out as SY flash blocks, looked up by the firmware's own directory lookup
//! `0xC0096264` with no library hooks (`docs/research/sy-pitch-ffs-route.md`, ninth hunt of the SY
//! pitch entry). Needs the local images (`NS4_LLE_DIR`); prints `SKIPPED` without them.

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Hook, Machine, Stop};

const MAIN_LOOP: u32 = 0xC00A_0248;
const SAMPLE_MANAGER: u32 = 0xC055_D9B0;
/// File directory lookup `(storage, entry, out)`; returns 0 served, 6 not found. VERIFIED: listing
/// `0xC0096264..0xC00962A4` (`cmp r8, start + count`, `mov sl, #6`), runs below.
const LOOKUP: u32 = 0xC009_6264;
/// Block re-class: sets `[rec + 2] = [rec + 4] = 0` and programs the flash header word 0.
/// VERIFIED: listing `0xC0050524..0xC00506FC`, called from the check `0xC0096500` at `0xC0096D80`.
const RETIRE: u32 = 0xC005_0524;
const BLOCK_WORDS: u32 = 0x8000;
/// First data halfword of a block (the header is 0x40 halfwords = 0x80 bytes, s23 of golden-audio).
const DATA_AT: u32 = 0x40;
/// Record array of the SY block table (`0x10` bytes per block, `[dir + 0x2C]` points at the
/// vector). EMPIRICAL: object dump after the boot, `0x901BE640 + 0x10 * block`.
const RECORDS: u32 = 0x901B_E640;
const OUT: u32 = 0x90FE_1000;
const FILE_ID: u32 = 5;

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
    m.add_hook(RETIRE, Hook::CaptureCall);
    let (_, _, stop) = m.boot_system(1_500_000_000, &mut IdleStats::default());
    if !matches!(stop, Stop::StopPc) {
        return None;
    }
    assert_eq!(m.cpu.pc(), MAIN_LOOP);
    Some(m)
}

/// Block `b` gets header halfwords `(id, seq)` as the ARM reads them (byte swapped: the flash word
/// `5 << 8` arrives as 5).
fn header(d: &mut FlashDevice, b: u32, id: u32, seq: u32) {
    d.array.insert(b * BLOCK_WORDS, id << 8);
    d.array.insert(b * BLOCK_WORDS + 1, seq << 8);
}

/// Blocks 3, 4, 5 keyed `(5, 1..3)` with one data halfword at `0x40`.
fn three_blocks_without_a_file_header(d: &mut FlashDevice) {
    for k in 0..3 {
        header(d, 3 + k, FILE_ID, k + 1);
        d.array.insert((3 + k) * BLOCK_WORDS + DATA_AT, 0x1234);
    }
}

/// One block keyed `(5, 0)` with the 12 byte file header zero (length 0, second word not `-1`).
fn one_block_with_a_file_header(d: &mut FlashDevice) {
    header(d, 3, FILE_ID, 0);
    for i in 0..6 {
        d.array.insert(3 * BLOCK_WORDS + 0x3F + i, 0);
    }
}

/// Two blocks keyed `(5, 0)` and `(5, 1)`: word 0 of the file header is the length `0x10000`.
fn two_blocks(d: &mut FlashDevice) {
    header(d, 3, FILE_ID, 0);
    header(d, 4, FILE_ID, 1);
    for i in 0..6 {
        d.array.insert(3 * BLOCK_WORDS + 0x3F + i, 0);
    }
    d.array.insert(3 * BLOCK_WORDS + 0x40, 0x0100);
}

fn dir_of(m: &mut Machine) -> (u32, u32) {
    let manager = m.read32(SAMPLE_MANAGER);
    let device = m.read32(manager);
    (device, m.read32(device + 0x60))
}

#[test]
fn live_blocks_without_a_file_header_are_re_classed_and_the_lookup_misses() {
    // VERIFIED (this test, run): the scan stores `h0 = 5`, `h1 = k + 1` (pcs `0xC00512D8`,
    // `0xC00512F8`); then the flash check `0xC0096500` calls the re-class `0xC0050524` once (lr
    // `0xC0096D84`, count 3), which zeroes `+2` and `+4` of the records, counts the blocks in the
    // `[dir + 0x10]` class and programs the headers with the buffered program commands `0x25` /
    // `0x29` (3 each; `FlashDevice` ignores them, so the array keeps the old word). The firmware
    // lookup of id 5 returns 6 (not found).
    let Some(mut m) = boot_with(three_blocks_without_a_file_header) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let (device, dir) = dir_of(&mut m);
    assert_eq!(
        m.read32(dir + 0x10),
        3,
        "three blocks in the [dir + 0x10] class"
    );
    assert_eq!(m.read32(dir + 0x14), 0);
    for b in 3..6u32 {
        let rec = RECORDS + 0x10 * b;
        assert_eq!(m.read32(rec) & 0xFFFF, b, "record index");
        assert_eq!(m.read32(rec + 4) & 0xFFFF, 0, "class field of block {b}");
    }
    let calls = m.call_captures.get(&RETIRE).expect("re-class called");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][3], 0xC009_6D84);
    let hist = &m.dsp_return.as_ref().unwrap().flash[&3].cmd_hist;
    assert_eq!((hist.get(&0x25), hist.get(&0x29)), (Some(&3), Some(&3)));
    let (r, stop) = m.call_preserving(LOOKUP, &[device, FILE_ID, OUT], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 6, "lookup of id 5 over the three live blocks");
}

#[test]
fn a_block_with_h1_zero_and_a_zero_file_header_passes_the_check_and_the_lookup_serves_it() {
    // VERIFIED (this test, run): the first block of a file has `h1 = 0` (the check compares `h1`
    // with a counter that starts at 1, pc `0xC00968D8`), the 12 byte header at the block start
    // (flash halfwords `0x40 ..`; the first buffer halfword reads 0) holds the length (word 0, block
    // count `(length + 7 + 4 + 0xFF80) / 0xFF80` must equal the group size) and a second word that
    // is not `0xFFFFFFFF` (`-1` marks an unfinished file, the group is re-classed). With that the
    // re-class is not called, the block counts in the `[dir + 0x14]` class and the lookup returns 0
    // with a descriptor whose first word is `id << 16`. A two block file (length `0x10000`) boots
    // into a DSP status poll (`DM(0x9409F ..0xB6510)`, pc `0xC0248980`) the harness does not
    // answer, which is the next layer (not shown here).
    let Some(mut m) = boot_with(one_block_with_a_file_header) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let (device, dir) = dir_of(&mut m);
    assert!(!m.call_captures.contains_key(&RETIRE), "no re-class");
    assert_eq!((m.read32(dir + 0x10), m.read32(dir + 0x14)), (0, 1));
    let (r, stop) = m.call_preserving(LOOKUP, &[device, FILE_ID, OUT], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 0, "lookup of id 5");
    assert_eq!(m.read32(OUT), FILE_ID << 16);
}

#[test]
fn a_two_block_file_boots_once_the_checksum_go_word_is_answered_and_the_lookup_serves_it() {
    // VERIFIED (this test, run): the mount of a file with 2 blocks makes the ARM use the DSP flash
    // read service (`DM(0xB6000)`, `0xB6001`, claim `0x93DF6`), write two (address, count) pairs and
    // start the DSP checksum job with `DM(0xB6510) = 1` (pc `0xC02488C4`), then poll that word.
    // The SY clears it at once (`0x1C09BF`, SY listing), which `DspReturn` now does behind a flash;
    // without it the boot spins at pc `0xC0248980`. The lookup returns 0 with the length `0x10000`
    // in word 1 of the descriptor and the block count 2 in word 4. The job's result is not modelled
    // and the ARM does not re-class the blocks.
    let Some(mut m) = boot_with(two_blocks) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let (device, dir) = dir_of(&mut m);
    let d = m.dsp_return.as_ref().unwrap();
    assert_eq!(d.cks_jobs, 1);
    assert!(d.served > 0, "the read service was used");
    assert!(!m.call_captures.contains_key(&RETIRE));
    assert_eq!((m.read32(dir + 0x10), m.read32(dir + 0x14)), (0, 2));
    let (r, stop) = m.call_preserving(LOOKUP, &[device, FILE_ID, OUT], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 0);
    let desc: Vec<u32> = (0..5).map(|i| m.read32(OUT + 4 * i)).collect();
    assert_eq!((desc[0], desc[1], desc[4]), (FILE_ID << 16, 0x10000, 2));
}
