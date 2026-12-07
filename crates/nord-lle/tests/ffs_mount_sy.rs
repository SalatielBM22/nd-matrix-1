//! A synthetic sample file (no vendor bytes) laid out as SY blocks with `ffs_image` is mounted by
//! the ARM's boot and enters the sample manager pool (`docs/research/ffs-mount.md`). Needs the local
//! images (`NS4_LLE_DIR`); prints `SKIPPED` without them.

mod sy_flash_common;

use nord_arm::machine::Stop;
use nord_lle::ffs_image::{lay_out, synthetic_file, SY};
use nord_lle::sample_bind::{sample_device_image, SAMPLE_ID};
use sy_flash_common::*;

#[test]
fn a_synthetic_sample_is_mounted_and_known_to_the_sample_manager() {
    // VERIFIED (this test, run): the same result as the real 17 block `.nsmp4` of
    // `sy_sample_flash.rs`, with 150,000 synthetic bytes after the sample header: three blocks,
    // lookup returns 0 with length and block count, and the boot creates one pool object with
    // key `SAMPLE_ID` in the sample manager. The pool is built from the directory, so the sample's
    // content is not parsed by the mount (the content only has to exist).
    let image = sample_device_image(&synthetic_file(150_000, 9), "Synth Sample");
    let mut blocks = 0;
    let Some(mut m) = boot_with(|d| blocks = lay_out(d, SY, 3, SAMPLE_ID, &image)) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    let (device, dir) = dir_of(&mut m);
    assert_eq!((m.read32(dir + 0x10), m.read32(dir + 0x14)), (0, blocks));
    let (r, stop) = m.call_preserving(LOOKUP, &[device, SAMPLE_ID, OUT], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 0);
    let desc: Vec<u32> = (0..5).map(|i| m.read32(OUT + 4 * i)).collect();
    assert_eq!(
        (desc[0], desc[1], desc[4]),
        (SAMPLE_ID << 16, image.len() as u32, blocks)
    );
    let manager = m.read32(SAMPLE_MANAGER);
    let list = m.read32(manager + 4);
    let (begin, end) = (m.read32(list + 8), m.read32(list + 0xC));
    assert_eq!((end - begin) / 4, 1, "one pool object");
    let object = m.read32(begin);
    assert_eq!(m.read32(object + 4), SAMPLE_ID);
}
