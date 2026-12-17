//! The piano library list from a synthetic file, and the firmware's own select
//! (`docs/research/ffs-mount.md` s4). Needs the local images (`NS4_LLE_DIR`, with
//! `arm/eeprom-piano.bin`); prints `SKIPPED` without them.

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::library::device_image;
use nord_arm::machine::{Hook, Machine};
use nord_core::lle_io::PanelEvent;
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::ffs_image::{lay_out, synthetic_file, SMP};

/// List add `(list, device, entry)` (callers: the directory walk `0xC00BA1F8`). VERIFIED: listing
/// `0xC00B90F8`, which increments `[list]` and copies the name; run below.
const LIST_ADD: u32 = 0xC00B_90F8;
/// SMP piano layer A gate word. VERIFIED: golden-audio s22.
const GATE_A: u32 = 0x9403E;
const ONE: u32 = 0x3F80_0000;
const TURN_TICK: u32 = 300;

/// A synthetic piano file: name `name`, `CNSP` marker, synthetic body.
fn piano(name: &str) -> Vec<u8> {
    let mut npno = vec![0u8; 0x2C];
    npno.extend_from_slice(b"CNSP");
    npno.extend(synthetic_file(0x2000, 5));
    device_image(&npno, name)
}

/// Boots the real ARM with `image` as SMP file 1 (if any), optionally turns PIANO SELECT by
/// `detents` at tick 300 and runs `ticks`. Returns the machine and the SMP messages after the turn.
fn run(image: Option<&[u8]>, detents: i32, ticks: u32) -> Option<(Machine, Vec<(u32, u32)>)> {
    run_files(image.as_slice(), detents, ticks)
}

/// [`run`] with several SMP files, ids `1..=n` in order.
fn run_files(images: &[&[u8]], detents: i32, ticks: u32) -> Option<(Machine, Vec<(u32, u32)>)> {
    let dir = std::env::var("NS4_LLE_DIR").ok()?;
    let rd = |f: &str| std::fs::read(format!("{dir}/arm/{f}")).ok();
    let (code, sram, ee) = (
        rd("bank0_CODE.bin")?,
        rd("bank0_SRAM.bin")?,
        rd("eeprom-piano.bin")?,
    );
    let mut a = Arm0::boot_with(&code, &sram, Some(&ee), |m| {
        m.bus.capture_real_ports();
        m.install_dsp_return();
        let r = m.dsp_return.as_mut().unwrap();
        r.attach_flash(3, FlashDevice::sy());
        let mut smp = FlashDevice::smp();
        let mut first = 0;
        for (id, img) in (1..).zip(images) {
            first += lay_out(&mut smp, SMP, first, id, img);
        }
        r.attach_flash(4, smp);
        m.add_hook(m.layout.gpio_poll_pc, Hook::GpioReady);
        for pc in [LIST_ADD, m.layout.sound_select, m.layout.sound_loader] {
            m.add_hook(pc, Hook::CaptureCall);
        }
    })
    .ok()?;
    let (mut got, mut out) = (Vec::new(), Vec::new());
    for t in 0..ticks {
        if t == TURN_TICK && detents != 0 {
            a.panel(PanelEvent::Encoder {
                index: 7,
                delta: detents as _,
            });
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        if t >= TURN_TICK {
            got.extend(
                out.iter()
                    .filter(|m| m.comm == 4)
                    .map(|m| (m.word1, m.word2)),
            );
        }
    }
    Some((a.machine, got))
}

fn calls(m: &Machine, pc: u32) -> usize {
    m.call_captures.get(&pc).map_or(0, Vec::len)
}

#[test]
fn a_file_name_with_the_npno_extension_puts_one_entry_in_the_piano_list() {
    // VERIFIED (this test, run): the directory walk `0xC00BA1F8` builds `"<name>"` from the
    // header's first `[dev + 0x6C]` bytes and the list add `0xC00B90F8` only runs when the
    // extension compares equal to `npno` (`0xC00B9324` literal, `0xC00B9340` strcmp): a name
    // without `.npno` is skipped (no call), with it `[list]` goes from 0 to 1.
    let Some((mut m, _)) = run(Some(&piano("Synth Piano.npno")), 0, 600) else {
        eprintln!("SKIPPED: NS4_LLE_DIR or eeprom-piano.bin missing");
        return;
    };
    assert_eq!(calls(&m, LIST_ADD), 1);
    let list = m.call_captures[&LIST_ADD][0][0];
    assert_eq!(m.read32(list), 1, "one list entry");
    let (m, _) = run(Some(&piano("Synth Piano")), 0, 600).unwrap();
    assert_eq!(calls(&m, LIST_ADD), 0, "no extension, no entry");
    let (m, _) = run(None, 0, 600).unwrap();
    assert_eq!(calls(&m, LIST_ADD), 0, "no file, no entry");
}

#[test]
fn three_piano_select_detents_make_the_firmware_select_and_open_the_smp_gate() {
    // VERIFIED (this test, run): with the list entry a PIANO SELECT turn of +3 detents reaches the
    // firmware's own select `0xC00AAA58` once and the SMP gets `DM(0x9403E) = 1.0` four ticks after
    // the turn is decoded (golden-audio s22 asked what re-opens the gate); without the file the
    // same turn calls no select and the gate is never opened. One detent does not select
    // (probe, not asserted). The load op `0xC00C0444` is not called, the synthetic body is not a
    // real piano, and no (page, position) pair reaches the SMP.
    let img = piano("Synth Piano.npno");
    let Some((m, with)) = run(Some(&img), 3, 1000) else {
        eprintln!("SKIPPED: NS4_LLE_DIR or eeprom-piano.bin missing");
        return;
    };
    assert_eq!(calls(&m, m.layout.sound_select), 1);
    assert_eq!(calls(&m, m.layout.sound_loader), 0);
    assert!(with.contains(&(GATE_A, ONE)), "gate A opened");
    assert!(!with.iter().any(|&(w, _)| (0x9240A..0x92410).contains(&w)));
    let (m, without) = run(None, 3, 1000).unwrap();
    assert_eq!(calls(&m, m.layout.sound_select), 0);
    assert!(!without.contains(&(GATE_A, ONE)));
}

#[test]
fn a_real_npno_header_changes_nothing_the_select_finds_an_empty_pool() {
    // VERIFIED (this test, run, local oracle only: `arm/piano.npno` is never committed and the
    // test returns early without it): the first 100,000 bytes of a real `.npno` give the same
    // result as the synthetic body (one list entry, one select, gate A opened, no load op, no
    // pair). CORRECTION (ffs-mount s8): the slot state is 3 "Piano is broken" here, so the select
    // returns before it does anything; the pool was not empty. The select `0xC00AAA58(manager core, 1, 0)` called from `0xC011FDF8` walks the
    // manager's pool (`[core + 0x14]`, count word first) which only the load op `0xC00C0444` op 1
    // fills (listing `0xC00AAA58..0xC00AAA74` returns at once for a count of 0), so the body is not
    // what stops the pairs. The whole 148 MB file did not mount (no list entry; cause not found).
    let Ok(dir) = std::env::var("NS4_LLE_DIR") else {
        return;
    };
    let Ok(npno) = std::fs::read(format!("{dir}/arm/piano.npno")) else {
        eprintln!("SKIPPED: arm/piano.npno missing");
        return;
    };
    let img = device_image(&npno[..100_000.min(npno.len())], "Real Piano.npno");
    let Some((m, got)) = run(Some(&img), 3, 1500) else {
        return;
    };
    assert_eq!(
        (
            calls(&m, LIST_ADD),
            calls(&m, m.layout.sound_select),
            calls(&m, m.layout.sound_loader),
        ),
        (1, 1, 0)
    );
    assert_eq!(
        m.call_captures[&m.layout.sound_select][0][3], 0xC011_FDFC,
        "called from the piano select view"
    );
    assert!(got.contains(&(GATE_A, ONE)));
    assert!(!got.iter().any(|&(w, _)| (0x9240A..0x92410).contains(&w)));
}

#[test]
fn naming_the_file_after_the_programs_piano_does_not_make_the_firmware_load_it() {
    // VERIFIED (this test, run; local oracle only): `eeprom-piano.bin` stores the piano name
    // "Astoria Grand". A library file with that name (and a suffix form of the real header) is
    // listed and selected after the +3 turn, but the load op `0xC00C0444` is still not called, so
    // a name mismatch is not what withholds the load (docs/research/ffs-mount.md s6).
    for name in ["Astoria Grand.npno", "Astoria Grand Stw O Lrg.npno"] {
        let Some((m, _)) = run(Some(&piano(name)), 3, 1000) else {
            eprintln!("SKIPPED: NS4_LLE_DIR or eeprom-piano.bin missing");
            return;
        };
        assert_eq!(
            (
                calls(&m, LIST_ADD),
                calls(&m, m.layout.sound_select),
                calls(&m, m.layout.sound_loader),
            ),
            (1, 1, 0),
            "{name}"
        );
    }
}

#[test]
fn the_selected_entry_is_the_list_index_and_the_load_op_stays_uncalled() {
    // VERIFIED (this test, run; local oracle only): with four library files (ids 1..4) the PIANO
    // SELECT turn passes the entry to the firmware's select as `r1`: +3 detents select entries 1
    // then 3 (one select per step of the turn). The load op `0xC00C0444` is not called for any
    // of them, so a one entry list was not what withheld the load (docs/research/ffs-mount.md s7).
    let files: Vec<Vec<u8>> = (1..=4).map(|i| piano(&format!("Piano {i}.npno"))).collect();
    let refs: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let Some((m, _)) = run_files(&refs, 3, 1000) else {
        eprintln!("SKIPPED: NS4_LLE_DIR or eeprom-piano.bin missing");
        return;
    };
    let entries: Vec<u32> = m.call_captures[&m.layout.sound_select]
        .iter()
        .map(|c| c[1])
        .collect();
    assert_eq!(entries, [1, 3]);
    assert_eq!(calls(&m, m.layout.sound_loader), 0);
}
