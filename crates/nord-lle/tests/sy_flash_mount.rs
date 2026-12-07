//! A file laid out as SY flash blocks, looked up by the firmware's own directory lookup
//! `0xC0096264` with no library hooks (`docs/research/sy-pitch-ffs-route.md`, ninth hunt of the SY
//! pitch entry). Needs the local images (`NS4_LLE_DIR`); prints `SKIPPED` without them.

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Hook, Machine, Stop};

const MAIN_LOOP: u32 = 0xC00A_0248;
const SAMPLE_MANAGER: u32 = 0xC055_D9B0;
/// File directory lookup `(storage, entry, out)`; returns 0 served, 6 not found. VERIFIED: listing
/// `0xC0096264..0xC00962A4` (`cmp r8, start + count`, `mov sl, #6`), run below.
const LOOKUP: u32 = 0xC009_6264;
const BLOCK_WORDS: u32 = 0x8000;
/// First data halfword of a block (the header is 0x40 halfwords = 0x80 bytes, s23 of golden-audio).
const DATA_AT: u32 = 0x40;
/// Record array of the SY block table (`0x10` bytes per block, `[dir + 0x2C]` points at the
/// vector). EMPIRICAL: object dump after the boot, `0x901BE640 + 0x10 * block`.
const RECORDS: u32 = 0x901B_E640;
/// Block re-class function: sets `[rec + 2] = [rec + 4] = 0` and programs the flash header word 0.
/// VERIFIED: listing `0xC0050524..0xC00506FC`, called from the check `0xC0096500` at `0xC0096D80`.
const RETIRE: u32 = 0xC005_0524;
const OUT: u32 = 0x90FE_1000;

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
    assert!(matches!(stop, Stop::StopPc), "boot stopped at {stop:?}");
    assert_eq!(m.cpu.pc(), MAIN_LOOP);
    Some(m)
}

/// Blocks 3, 4, 5 get header halfwords `(id << 8, (k + 1) << 8)` (the ARM reads each halfword byte
/// swapped, so the file id 5 arrives as 5) and a data halfword at `0x40`.
fn three_live_blocks(d: &mut FlashDevice) {
    for k in 0..3u32 {
        let b = (3 + k) * BLOCK_WORDS;
        d.array.insert(b, 5 << 8);
        d.array.insert(b + 1, (k + 1) << 8);
        d.array.insert(b + DATA_AT, 0x1234);
    }
}

#[test]
fn live_blocks_are_scanned_with_the_header_halfwords_byte_swapped_and_the_lookup_still_misses() {
    // VERIFIED (this test, run): the scan stores `h0 = 5`, `h1 = k + 1`, key `0x5000k` for the
    // blocks (store trace pcs `0xC00512D8`, `0xC00512F8`, `0xC005130C`), yet after the boot the
    // records of blocks 3 to 5 read `+4 == 0` (the class field the lookup `0xC00507A4` compares,
    // overwritten from `0xC0050688..0xC0050698`, the sort's record move), the block table counts
    // them in the `[dir + 0x10]` class (3, as with the headers `h0 = 0`), and the firmware lookup of
    // file id 5 returns 6 (not found). A file therefore needs more than a run of blocks keyed
    // `(id, k)`: the layer above the block table is not satisfied by this layout (OQ22).
    let Some(mut m) = boot_with(three_live_blocks) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let manager = m.read32(SAMPLE_MANAGER);
    let device = m.read32(manager);
    let dir = m.read32(device + 0x60);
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
    // the check `0xC0096500` calls the re-class function once (lr `0xC0096D84`)
    let calls = m.call_captures.get(&RETIRE).expect("re-class called");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][3], 0xC009_6D84);
    let dsp = m.dsp_return.as_ref().unwrap();
    // the re-class programs the header with the buffered program commands `0x25` (write to
    // buffer) and `0x29` (confirm), once per block; `FlashDevice` ignores them, so the array keeps
    // the old word (a gap of the model, not of the firmware)
    let hist = &dsp.flash[&3].cmd_hist;
    assert_eq!((hist.get(&0x25), hist.get(&0x29)), (Some(&3), Some(&3)));
    let (r, stop) = m.call_preserving(LOOKUP, &[device, 5, OUT], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 6, "lookup of id 5 over the three live blocks");
}
