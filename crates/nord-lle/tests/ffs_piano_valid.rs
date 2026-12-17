//! A piano file the firmware's own validator accepts: the select proceeds, a note reaches the SMP
//! (`docs/research/ffs-mount.md` s8, bean ns4-veju, OQ49). Needs the local images (`NS4_LLE_DIR`
//! with `arm/bank0_CODE.bin`, `bank0_SRAM.bin`, `eeprom-piano.bin`); prints `SKIPPED` without them.

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::library::device_image;
use nord_arm::machine::{Hook, Machine};
use nord_core::lle_io::PanelEvent;
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::ffs_image::{lay_out, piano_file, synthetic_file, SMP};

const LIST_ADD: u32 = 0xC00B_90F8;
const SELECT: u32 = 0xC00A_AA58;
/// The select's tail call for a slot in state 0 (listing `0xC00AAC38`).
const ACTIVATE: u32 = 0xC00A_3988;
const LOADER: u32 = 0xC00C_0444;
/// Event router call sites: `blx` of the observer's slot `+0x1C` (listing `0xC00CCFB8 / 0xC00CCFD8`).
const OBSERVE: [u32; 2] = [0xC00C_CFB8, 0xC00C_CFD8];
const TURN_TICK: u32 = 300;
const NOTE_TICK: u32 = 700;
/// Sound slot state word `[slot + 0x64C0]`: 0 "Piano is ok", 1 "Unsupported version", 3 "Piano is
/// broken" (name table `0xC02AE0EC`, read by `0xC00B2920`).
const STATE_OK: u32 = 0;
const STATE_BROKEN: u32 = 3;

struct Run {
    m: Machine,
    /// `(tick, word1, word2)` of every SMP message from the turn on.
    smp: Vec<(u32, u32, u32)>,
}

fn run(img: &[u8], note: bool, ticks: u32) -> Option<Run> {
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
        lay_out(&mut smp, SMP, 0, 1, img);
        r.attach_flash(4, smp);
        m.add_hook(0xC006_CD60, Hook::GpioReady);
        for pc in [LIST_ADD, SELECT, ACTIVATE, LOADER] {
            m.add_hook(pc, Hook::CaptureCall);
        }
        for pc in OBSERVE {
            m.add_hook(pc, Hook::CaptureEvent);
        }
    })
    .ok()?;
    let (mut out, mut smp) = (Vec::new(), Vec::new());
    for t in 0..ticks {
        if t == TURN_TICK {
            a.panel(PanelEvent::Encoder {
                index: 7,
                delta: 3 as _,
            });
        }
        if note && t == NOTE_TICK {
            a.midi(&[0x90, 60, 100]);
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        if t >= TURN_TICK {
            smp.extend(
                out.iter()
                    .filter(|m| m.comm == 4)
                    .map(|m| (t, m.word1, m.word2)),
            );
        }
    }
    Some(Run { m: a.machine, smp })
}

fn calls(m: &Machine, pc: u32) -> usize {
    m.call_captures.get(&pc).map_or(0, Vec::len)
}

/// State word of list entry 0: list from the list add's argument, `[list + 8]` -> array.
fn slot_state(m: &mut Machine) -> u32 {
    let list = m.call_captures[&LIST_ADD][0][0];
    let table = m.read32(list + 8);
    let array = m.read32(table);
    let slot = m.read32(array);
    m.read32(slot + 0x64C0)
}

macro_rules! run_or_skip {
    ($img:expr, $note:expr, $ticks:expr) => {
        match run($img, $note, $ticks) {
            Some(r) => r,
            None => {
                eprintln!("SKIPPED: NS4_LLE_DIR or eeprom-piano.bin missing");
                return;
            }
        }
    };
}

#[test]
fn a_piano_with_the_version_halfwords_is_ok_and_the_select_reaches_the_activation() {
    // VERIFIED (this test, run, local oracle): the validator `0xC00B92E4` marks the slot of
    // `piano_file` "Piano is ok" (state 0); the PIANO SELECT +3 turn then runs the select, which
    // tail-calls `0xC00A3988` (listing `0xC00AAC38`) once. The load op is not needed for this.
    let mut r = run_or_skip!(&piano_file("Synth Piano.npno", 0x2000), false, 1000);
    assert_eq!(slot_state(&mut r.m), STATE_OK);
    assert_eq!(calls(&r.m, SELECT), 1);
    assert_eq!(calls(&r.m, ACTIVATE), 1);
    assert_eq!(calls(&r.m, LOADER), 0);
}

#[test]
fn a_random_body_is_broken_and_the_select_returns_before_the_activation() {
    // VERIFIED (this test, run): the old synthetic body (random bytes, no shift) is state 3, so
    // the select (`0xC00AAA58`, listing `0xC00AAAF8`) returns 5 at once: this, not an empty pool,
    // is why the select of ffs-mount s4 to s7 never went further.
    let mut npno = vec![0u8; 0x2C];
    npno.extend_from_slice(b"CNSP");
    npno.extend(synthetic_file(0x2000, 5));
    let mut r = run_or_skip!(&device_image(&npno, "Synth Piano.npno"), false, 1000);
    assert_eq!(slot_state(&mut r.m), STATE_BROKEN);
    assert_eq!(calls(&r.m, SELECT), 1);
    assert_eq!(calls(&r.m, ACTIVATE), 0);
}

#[test]
fn a_note_after_the_select_reaches_the_smp_only_with_a_valid_piano() {
    // VERIFIED (this test, run): MIDI note on 60 at tick 700 after the +3 select. With the valid
    // file the SMP gets the voice start words (first at tick 701, e.g. `DM(0x92856) = 1.0` and the
    // velocity gain `DM(0x92858)`; 29 words after the note tick in this run); with the broken one nothing follows the settle write. No
    // `DM(0x9240A..)` pair arrives in 1,500 ticks in either run (the sample tables are empty).
    let ok = run_or_skip!(&piano_file("Synth Piano.npno", 0x2000), true, 1500);
    let after: Vec<_> = ok.smp.iter().filter(|m| m.0 > NOTE_TICK).collect();
    assert!(after.len() >= 20, "{} words", after.len());
    assert!(after.iter().any(|m| (m.1, m.2) == (0x92856, 0x3F80_0000)));
    assert!(!ok.smp.iter().any(|m| (0x9240A..0x92410).contains(&m.1)));
    let mut npno = vec![0u8; 0x2C];
    npno.extend_from_slice(b"CNSP");
    npno.extend(synthetic_file(0x2000, 5));
    let bad = run_or_skip!(&device_image(&npno, "Synth Piano.npno"), true, 1500);
    assert!(bad.smp.iter().filter(|m| m.0 > NOTE_TICK).count() < 5);
}

#[test]
fn the_event_router_delivers_only_types_2_to_5_and_never_the_counted_type_0xb() {
    // VERIFIED (this test, run): types `[ev + 4]` seen by the observer calls at `0xC00CCFD8` over
    // the boot, the select turn and a note: exactly {2, 3, 4, 5}; the site `0xC00CCFB8` is never
    // reached. The observers `0xC00BB764` count type 5 and type 0xB only, and 0xB never arrives,
    // so no event the harness lacks sits between the select and the activation.
    let r = run_or_skip!(&piano_file("Synth Piano.npno", 0x2000), true, 1500);
    let types: std::collections::BTreeSet<u32> = r.m.call_captures[&OBSERVE[1]]
        .iter()
        .map(|c| c[2])
        .collect();
    assert_eq!(types, [2, 3, 4, 5].into());
    assert_eq!(calls(&r.m, OBSERVE[0]), 0);
}
