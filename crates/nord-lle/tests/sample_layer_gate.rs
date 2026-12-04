//! Why `sy-key` is silent: a recalled SAMPLE program flags its synth layer, but the layer's sample
//! slot list stays empty, so the synth voice event ends before any SY message
//! (`docs/research/golden-audio.md` s7, `tools/arm_sample_probe.py`).
//!
//! Needs the local images (`NS4_LLE_DIR`, `arm/eeprom-sample.bin`); prints `SKIPPED` without them.

use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::sample_bind::bind_samples;

/// Per-layer synth object table, slot list pointer, status word and SY comm number.
/// EMPIRICAL: `tools/arm_sample_probe.py` (`SYNTH_LAYER_TABLE`, `SLOT_LIST_OFFSET`,
/// `STATUS_OFFSET`, run on the v1.66 images; the Rust boot reads the same words, this test).
const LAYER_TABLE: u32 = 0xC05B_028C;
const SLOT_LIST: u32 = 0x4C0;
const STATUS: u32 = 0x4BC;
const SY_COMM: u8 = 3;

fn images() -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let dir = std::env::var("NS4_LLE_DIR").ok()?;
    let rd = |f: &str| std::fs::read(format!("{dir}/arm/{f}")).ok();
    Some((
        rd("bank0_CODE.bin")?,
        rd("bank0_SRAM.bin")?,
        rd("eeprom-sample.bin")?,
    ))
}

/// `(flag byte, slot 0)` of synth layer `l`.
fn layer(a: &mut Arm0, l: u32) -> (u32, u32) {
    let obj = a.machine.read32(LAYER_TABLE + 4 * l);
    let list = a.machine.read32(obj + SLOT_LIST);
    let slot0 = if list == 0 { 0 } else { a.machine.read32(list) };
    (a.machine.read32(obj + STATUS) & 0xFF, slot0)
}

#[test]
fn a_sample_program_flags_its_layer_but_no_sample_is_ever_bound_and_the_sy_gets_nothing() {
    let Some((code, sram, eeprom)) = images() else {
        eprintln!(
            "SKIPPED: NS4_LLE_DIR or arm/eeprom-sample.bin missing, sample layer gate not checked"
        );
        return;
    };
    let mut a = Arm0::boot(&code, &sram, Some(&eeprom)).expect("boot");
    assert_eq!(
        layer(&mut a, 0),
        (1, 0),
        "layer 0 flagged SAMPLE, slot 0 empty after the boot"
    );
    let mut sy = 0usize;
    let mut out = Vec::new();
    for t in 0..2500u32 {
        if t == 312 {
            a.midi(&[0x90, 60, 100]);
        }
        if t == 1562 {
            a.midi(&[0x80, 60, 0]);
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        sy += out.iter().filter(|m| m.comm == SY_COMM).count();
    }
    assert_eq!(
        layer(&mut a, 0),
        (1, 0),
        "a note on and off binds no sample"
    );
    assert_eq!(
        sy, 0,
        "the ARM sends the SY no message after the boot, key or not"
    );
}

/// With one library sample bound to the flagged layer (what `tools/arm_dsp_capture.py`
/// `bind_samples` does in the Python harness) the layer's slot 0 is filled and the ARM starts
/// the SAMPLE voice: the SY gets messages after the note.
#[test]
fn a_bound_sample_fills_the_slot_and_the_note_reaches_the_sy() {
    let Some((code, sram, eeprom)) = images() else {
        eprintln!("SKIPPED: NS4_LLE_DIR or arm/eeprom-sample.bin missing, sample bind not checked");
        return;
    };
    let dir = std::env::var("NS4_LLE_DIR").unwrap();
    let Ok(sample) = std::fs::read(format!("{dir}/arm/sample.nsmp4")) else {
        eprintln!("SKIPPED: arm/sample.nsmp4 missing, sample bind not checked");
        return;
    };
    let mut a = Arm0::boot(&code, &sram, Some(&eeprom)).expect("boot");
    let r = bind_samples(&mut a.machine, &sample).expect("bind");
    assert_eq!(r.layers, vec![0], "only layer 0 is flagged");
    assert_eq!(r.load_status, 0, "the real loader says Sample is ok");
    assert_ne!(layer(&mut a, 0).1, 0, "slot 0 holds the pool object");
    let mut sy = 0usize;
    let mut out = Vec::new();
    for t in 0..2500u32 {
        if t == 312 {
            a.midi(&[0x90, 60, 100]);
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        sy += out.iter().filter(|m| m.comm == SY_COMM).count();
    }
    assert!(
        sy > 0,
        "a bound sample lets the voice event send the SY messages"
    );
}
