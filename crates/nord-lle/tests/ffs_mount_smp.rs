//! Synthetic files laid out as SMP flash blocks, mounted by the ARM's own boot
//! (`docs/research/ffs-mount.md`). No vendor bytes: the content is `ffs_image::synthetic_file`.
//! Needs the local images (`NS4_LLE_DIR`); prints `SKIPPED` without them.

mod sy_flash_common;

use nord_arm::machine::library::device_image;
use nord_arm::machine::Stop;
use nord_lle::ffs_image::{blocks_for, lay_out, locate_all, synthetic_file, SMP};
use sy_flash_common::*;

const SMP_BLOCK_BYTES: u32 = 0x2_0000;
const SMP_DATA_BYTES: u32 = 0x1_FF00;

/// A synthetic piano library file as the firmware's device image (header, then the body).
fn piano_image(body: usize) -> Vec<u8> {
    let mut npno = vec![0u8; 0x2C];
    npno.extend(synthetic_file(body, 5));
    device_image(&npno, "Synth Piano")
}

#[test]
fn a_one_block_smp_file_is_mounted_and_the_lookup_serves_it() {
    // VERIFIED (this test, run): one block keyed `(1, 0)` laid out with the SMP geometry (stride
    // `0x10000` halfwords, header `0x80` halfwords) is counted in the `[dir + 0x14]` class of the
    // first SMP device (volume 0 of the sound library managers) and the lookup returns 0.
    let image = piano_image(0x2000);
    let mut blocks = 0;
    let Some(mut m) = boot_both(|_| {}, |d| blocks = lay_out(d, SMP, 0, 1, &image)) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    assert_eq!(blocks, 1);
    let devs = find_devices(&mut m, SMP_BLOCK_BYTES, SMP_DATA_BYTES);
    assert_eq!(devs.len(), 2, "the two SMP block tables");
    let (dev, dir) = devs[0];
    assert_eq!((m.read32(dir + 0x10), m.read32(dir + 0x14)), (0, 1));
    assert_eq!(
        m.read32(devs[1].1 + 0x14),
        0,
        "the 112 block region is empty"
    );
    let lookup = m.layout.dir_lookup;
    let (r, stop) = m.call_preserving(lookup, &[dev, 1, OUT], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 0);
    assert_eq!(m.read32(OUT), 1 << 16);
    assert_eq!(m.read32(OUT + 4), image.len() as u32);
}

#[test]
fn a_two_block_smp_file_mounts_once_the_smp_service_and_go_word_are_answered() {
    // VERIFIED (this test, run): the file header of a group is read through the SMP flash read
    // service (`DM(0xB637B)` halfword address, `DM(0xB637C)` word count, staging `DM(0x96000..)`,
    // no claim word) and the check starts the SMP checksum job at `DM(0x9409F)`. Without the SMP
    // mailbox the header reads zero, the block count disagrees with the group and the blocks are
    // re-classed (`+0x10 = 2`); without the go word clear the boot stalls at pc `0xC0248958`.
    let image = piano_image(0x30000);
    let mut blocks = 0;
    let Some(mut m) = boot_both(|_| {}, |d| blocks = lay_out(d, SMP, 0, 1, &image)) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    assert_eq!(blocks, blocks_for(SMP, image.len()));
    assert_eq!(blocks, 2);
    let devs = find_devices(&mut m, SMP_BLOCK_BYTES, SMP_DATA_BYTES);
    let (dev, dir) = devs[0];
    assert_eq!((m.read32(dir + 0x10), m.read32(dir + 0x14)), (0, 2));
    assert!(!m.call_captures.contains_key(&RETIRE), "no re-class");
    let d = m.dsp_return.as_ref().unwrap();
    assert_eq!(d.cks_jobs, 1);
    assert!(d.served > 0);
    let lookup = m.layout.dir_lookup;
    let (r, stop) = m.call_preserving(lookup, &[dev, 1, OUT], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 0);
    let desc: Vec<u32> = (0..5).map(|i| m.read32(OUT + 4 * i)).collect();
    assert_eq!(
        (desc[0], desc[1], desc[4]),
        (1 << 16, image.len() as u32, 2)
    );
}

#[test]
fn the_firmware_reads_the_mounted_smp_file_itself_at_boot() {
    // VERIFIED (this test, run): with a file mounted the boot's own library code looks up entry 1
    // on the SMP device (callers `0xC0239B78`, `0xC023A0A0`, `0xC00BA294`) and reads its header
    // (`0xC0094EA0`, three more reads), and without the file it only asks the other storage.
    // NOT reached: the sound manager load (`0xC00C0444`), the select (`0xC00AAA58`) and the sample
    // loader (`0xC01D710C`): no pair is sent to the SMP and no sample is selected (the turn that reaches select is in s4 of the note, `ffs_library_list.rs`).
    let image = piano_image(0x2000);
    let count = |m: &nord_arm::machine::Machine, pc: u32, dev: u32| {
        m.call_captures
            .get(&pc)
            .map_or(0, |v| v.iter().filter(|c| c[0] == dev).count())
    };
    let Some(mut with) = boot_both(
        |_| {},
        |d| {
            lay_out(d, SMP, 0, 1, &image);
        },
    ) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let without = boot_both(|_| {}, |_| {}).expect("boot");
    let dev = find_devices(&mut with, SMP_BLOCK_BYTES, SMP_DATA_BYTES)[0].0;
    let lookup = with.layout.dir_lookup;
    let file_read = with.layout.file_read;
    assert!(count(&with, lookup, dev) >= 3, "lookups on the SMP volume");
    assert!(count(&with, file_read, dev) >= 3, "header reads on it");
    assert_eq!(count(&without, lookup, dev), 0);
    for pc in [
        with.layout.sound_loader,
        with.layout.sound_select,
        0xC01D_710C,
    ] {
        assert!(!with.call_captures.contains_key(&pc), "{pc:x} not reached");
    }
}

#[test]
fn the_ffs_entry_points_are_found_by_their_code_signature() {
    // VERIFIED (this test, run): each signature is unique in the v1.66 image and gives the address
    // the format notes use; another OS version fails with a message that names the entry point.
    let Ok(dir) = std::env::var("NS4_LLE_DIR") else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set");
        return;
    };
    let Ok(code) = std::fs::read(format!("{dir}/arm/bank0_CODE.bin")) else {
        eprintln!("SKIPPED: bank0_CODE.bin missing");
        return;
    };
    let found = locate_all(&code, 0xC000_0000).expect("signatures");
    assert_eq!(found, [LOOKUP, 0xC005_07A4, RETIRE]);
}
