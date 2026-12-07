//! A real `.nsmp4` laid out as SY flash blocks and mounted by the firmware's own boot, with no
//! library hooks (`docs/research/sy-pitch-ffs-route.md`, follow-up 2). Needs the local images and
//! `arm/sample.nsmp4` in `NS4_LLE_DIR` (never committed, D20); prints `SKIPPED` without them.

mod sy_flash_common;

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::Stop;
use nord_lle::sample_bind::{sample_device_image, SAMPLE_ID, SAMPLE_LOADER};
use sy_flash_common::*;

const PAIR: u32 = 0x90FF_0000;
/// Data bytes per block (`[device + 0x14]`, boot dump) and the stream header before the file:
/// length, two words (EMPIRICAL: `lookup` returns the length from word 0; word 1 only has to differ
/// from `0xFFFF_FFFF`, word 2 is never read in these tests).
const DATA: usize = 0xFF80;
const STREAM_HEAD: usize = 12;

/// Lays `file` out as blocks from `first` keyed `(id, 0..)`: the stream `length, 0, 0, file` as
/// big endian halfwords from halfword `0x40` of each block. Returns the block count.
fn lay_out(d: &mut FlashDevice, first: u32, id: u32, file: &[u8]) -> u32 {
    let mut stream = Vec::with_capacity(file.len() + STREAM_HEAD);
    stream.extend_from_slice(&(file.len() as u32).to_le_bytes());
    stream.extend_from_slice(&[0u8; 8]);
    stream.extend_from_slice(file);
    let blocks = stream.len().div_ceil(DATA) as u32;
    for b in 0..blocks {
        header(d, first + b, id, b);
        let part = &stream[b as usize * DATA..stream.len().min((b as usize + 1) * DATA)];
        for (i, c) in part.chunks(2).enumerate() {
            let hw = (u32::from(c[0]) << 8) | u32::from(*c.get(1).unwrap_or(&0));
            d.array
                .insert((first + b) * BLOCK_WORDS + DATA_AT + i as u32, hw);
        }
    }
    blocks
}

#[test]
fn a_laid_out_sample_is_mounted_by_the_boot_and_known_to_the_sample_manager() {
    // VERIFIED (this test, run): with the 17 blocks of a 1.1 MB sample keyed `(1, 0..16)` the boot
    // scan counts them in the `[dir + 0x14]` class, the firmware lookup returns 0 with the file
    // length in word 1 and the block count in word 4, and the boot itself puts one object with
    // key 1 in the sample manager pool (`[manager + 4]` list; no hook, no bind). The sample loader
    // then answers 0xA at `0xC01D71C0` ("already in the pool"), so a run of it after the boot
    // proves nothing about the file read; the boot's own read of the file is the 64 word service
    // reads over every block (checksum job).
    let Ok(dir) = std::env::var("NS4_LLE_DIR") else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set");
        return;
    };
    let Ok(sample) = std::fs::read(format!("{dir}/arm/sample.nsmp4")) else {
        eprintln!("SKIPPED: arm/sample.nsmp4 missing");
        return;
    };
    let image = sample_device_image(&sample, "Sample");
    let mut blocks = 0;
    let Some(mut m) = boot_with(|d| blocks = lay_out(d, 3, SAMPLE_ID, &image)) else {
        eprintln!("SKIPPED: boot images incomplete");
        return;
    };
    let (device, directory) = dir_of(&mut m);
    assert_eq!(
        (m.read32(directory + 0x10), m.read32(directory + 0x14)),
        (0, blocks)
    );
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
    m.write32(PAIR, SAMPLE_ID << 16);
    m.write32(PAIR + 4, 0xFFFF_FFFF);
    let (r, stop) = m.call_preserving(SAMPLE_LOADER, &[manager, PAIR, PAIR + 4], 50_000_000);
    assert!(matches!(stop, Stop::Until), "{stop:?}");
    assert_eq!(r, 0xA);
}
