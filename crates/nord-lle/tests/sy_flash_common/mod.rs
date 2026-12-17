//! Shared set-up of the SY flash tests: a boot against a `FlashDevice` filled by the caller, the
//! block header writer and the directory lookup of the sample manager.
#![allow(dead_code)]

pub mod lay_out;

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Hook, Machine, Stop};

pub const MAIN_LOOP: u32 = 0xC00A_0248;
pub const SAMPLE_MANAGER: u32 = 0xC055_D9B0;
/// File directory lookup `(storage, entry, out)`; returns 0 served, 6 not found. VERIFIED: listing
/// `0xC0096264..0xC00962A4` (`cmp r8, start + count`, `mov sl, #6`), runs below.
pub const LOOKUP: u32 = 0xC009_6264;
/// Block re-class: sets `[rec + 2] = [rec + 4] = 0` and programs the flash header word 0.
/// VERIFIED: listing `0xC0050524..0xC00506FC`, called from the check `0xC0096500` at `0xC0096D80`.
pub const RETIRE: u32 = 0xC005_0524;
pub const BLOCK_WORDS: u32 = 0x8000;
/// First data halfword of a block (the header is 0x40 halfwords = 0x80 bytes, s23 of golden-audio).
pub const DATA_AT: u32 = 0x40;
/// Record array of the SY block table (`0x10` bytes per block, `[dir + 0x2C]` points at the
/// vector). EMPIRICAL: object dump after the boot, `0x901BE640 + 0x10 * block`.
pub const RECORDS: u32 = 0x901B_E640;
pub const OUT: u32 = 0x90FE_1000;
pub const FILE_ID: u32 = 5;

pub fn boot_with(setup: impl FnOnce(&mut FlashDevice)) -> Option<Machine> {
    boot_both(setup, |_| {})
}

/// [`boot_with`] with a setup for the SMP flash too.
pub fn boot_both(
    setup: impl FnOnce(&mut FlashDevice),
    smp_setup: impl FnOnce(&mut FlashDevice),
) -> Option<Machine> {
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
    let mut smp = FlashDevice::smp();
    smp_setup(&mut smp);
    r.attach_flash(4, smp);
    m.add_hook(m.layout.gpio_poll_pc, Hook::GpioReady);
    m.add_hook(RETIRE, Hook::CaptureCall);
    for pc in [
        m.layout.sound_loader,
        m.layout.sound_select,
        0xC01D_710C,
        m.layout.dir_lookup,
        m.layout.file_read,
    ] {
        m.add_hook(pc, Hook::CaptureCall);
    }
    let (_, _, stop) = m.boot_system(1_500_000_000, &mut IdleStats::default());
    if !matches!(stop, Stop::StopPc) {
        eprintln!("boot stopped at {stop:?}, pc {:#x}", m.cpu.pc());
        if std::env::var("FFS_KEEP").is_ok() {
            return Some(m);
        }
        return None;
    }
    assert_eq!(m.cpu.pc(), m.layout.main_loop);
    Some(m)
}

/// Block `b` gets header halfwords `(id, seq)` as the ARM reads them (byte swapped: the flash word
/// `5 << 8` arrives as 5).
pub fn header(d: &mut FlashDevice, b: u32, id: u32, seq: u32) {
    nord_lle::ffs_image::header(d, nord_lle::ffs_image::SY, b, id, seq);
}

pub fn dir_of(m: &mut Machine) -> (u32, u32) {
    let manager = m.read32(SAMPLE_MANAGER);
    let device = m.read32(manager);
    (device, m.read32(device + 0x60))
}

/// Block table devices found by signature (block bytes, data bytes at `+0x10`, `+0x14`) in the
/// boot heap: version tolerant, no fixed address. Returns `(device, directory)` pairs in heap order.
pub fn find_devices(m: &mut Machine, block_bytes: u32, data_bytes: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut a = 0x9000_0000u32;
    while a < 0x9100_0000 {
        if m.read32(a) == block_bytes && m.read32(a + 4) == data_bytes {
            let dev = a - 0x10;
            out.push((dev, m.read32(dev + 0x60)));
        }
        a += 4;
    }
    out
}
