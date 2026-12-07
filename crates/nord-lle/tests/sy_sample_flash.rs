//! A real `.nsmp4` laid out as SY flash blocks and mounted by the firmware's own boot, with no
//! library hooks (`docs/research/sy-pitch-ffs-route.md`, follow-up 2). Needs the local images and
//! `arm/sample.nsmp4` in `NS4_LLE_DIR` (never committed, D20); prints `SKIPPED` without them.

mod sy_flash_common;

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::Hook;
use nord_arm::machine::Stop;
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::sample_bind::{bind_samples, flagged_layers, LAYER_TABLE, SAMPLE_BIND, SLOT_LIST};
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

/// SY voice messages (`comm` 3, port 1, DM words from `0x1000`, no flash bus) after the key.
type SyWord = (u32, u32);

/// Plays note 60 at tick 312 for 2500 ticks and returns the SY DM writes sent after it.
fn play(a: &mut Arm0) -> Vec<SyWord> {
    let (mut out, mut got) = (Vec::new(), Vec::new());
    for t in 0..2500u32 {
        if t == 312 {
            a.midi(&[0x90, 60, 100]);
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        let voice = |m: &&nord_arm::machine::system::Message| {
            m.comm == 3
                && t >= 312
                && (m.word1 & 0x0FFF_FFFF) >= 0x1000
                && m.word1 & 0x0F00_0000 == 0
        };
        got.extend(out.iter().filter(voice).map(|m| (m.word1, m.word2)));
    }
    got
}

#[test]
fn the_flash_route_sends_the_sy_the_same_voice_words_as_the_library_stand_in() {
    // VERIFIED (this test, run): a SAMPLE program recalled against the sample laid out in flash (no
    // hook; the slot binder gets the pool object the boot created) and the same program against
    // the library stand-in (`bind_samples`) send the SY the same 17 DM writes after note 60,
    // among them the pitch pairs `DM(0x9240A..0x9240F)` = `0xC, 0x2C60, 0xD, 0xB40, 0xD, 0xBE0`.
    // So the stand-in values equal what the firmware computes from the real file; the writer of the
    // SY pitch entry `e` (`DM(0x9354A + index)`) is still not among these words.
    let Ok(dir) = std::env::var("NS4_LLE_DIR") else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set");
        return;
    };
    let rd = |f: &str| std::fs::read(format!("{dir}/arm/{f}")).ok();
    let (Some(code), Some(sram), Some(ee), Some(sample)) = (
        rd("bank0_CODE.bin"),
        rd("bank0_SRAM.bin"),
        rd("eeprom-sample.bin"),
        rd("sample.nsmp4"),
    ) else {
        eprintln!("SKIPPED: images or arm/sample.nsmp4 missing");
        return;
    };
    let image = sample_device_image(&sample, "Sample");
    let mut flash = Arm0::boot_with(&code, &sram, Some(&ee), |m| {
        m.bus.capture_real_ports();
        m.install_dsp_return();
        let r = m.dsp_return.as_mut().unwrap();
        let mut sy = FlashDevice::sy();
        lay_out(&mut sy, 3, SAMPLE_ID, &image);
        r.attach_flash(3, sy);
        r.attach_flash(4, FlashDevice::smp());
        m.add_hook(0xC006_CD60, Hook::GpioReady);
    })
    .expect("boot with flash");
    let layers = flagged_layers(&mut flash.machine);
    assert_eq!(layers, vec![0]);
    let obj = flash.machine.read32(LAYER_TABLE);
    let list = flash.machine.read32(obj + SLOT_LIST);
    let (r, stop) = flash
        .machine
        .call_preserving(SAMPLE_BIND, &[list, SAMPLE_ID], 20_000_000);
    assert!((r, stop) == (0, Stop::Until), "{r} {stop:?}");
    assert_ne!(
        flash.machine.read32(list),
        0,
        "slot 0 holds the pool object"
    );
    let real = play(&mut flash);

    let mut standin = Arm0::boot(&code, &sram, Some(&ee)).expect("boot");
    bind_samples(&mut standin.machine, &sample).expect("bind");
    let hooked = play(&mut standin);

    assert_eq!(real.len(), 17);
    assert!(real.contains(&(0x9240A, 0xC)) && real.contains(&(0x9240B, 0x2C60)));
    assert_eq!(real, hooked);
}
