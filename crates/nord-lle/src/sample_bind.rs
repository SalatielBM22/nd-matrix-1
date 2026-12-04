//! Serve one library sample to the booted `Arm0` and bind it to every SAMPLE-flagged synth layer,
//! the way the Python harness does (`tools/arm_dsp_capture.py` `bind_samples`,
//! `tools/arm_sample_probe.py`).
//!
//! The Rust boot has no storage model: a recalled SAMPLE program sets the layer's sample flag but
//! the layer's sample slot list stays empty, so the synth voice event ends before any SY message
//! (`docs/research/golden-audio.md` s7). [`bind_samples`] stands in for the missing sample
//! library: it serves one `.nsmp4` as library entry 1, runs the firmware's own sample loader and
//! puts the loaded pool object in slot 0 of each flagged layer. The **caller** triggers it
//! (D20: file data is read at run time, never embedded); which sample the program asked for is not
//! known, so every layer gets the same stand-in (ASSUMED id 1, as in the Python harness).

use nord_arm::machine::{Machine, Stop};

use crate::sound_bind::{CALL_BUDGET, DIR_LOOKUP, FILE_READ};

/// Per-layer synth object table, slot list offset, flag word offset. EMPIRICAL:
/// `tools/arm_sample_probe.py` `SYNTH_LAYER_TABLE`, `SLOT_LIST_OFFSET`, `STATUS_OFFSET` (Python
/// run on v1.66); the Rust boot reads the same words (`tests/sample_layer_gate.rs`).
pub const LAYER_TABLE: u32 = 0xC05B_028C;
pub const SLOT_LIST: u32 = 0x4C0;
pub const FLAG: u32 = 0x4BC;
/// Synth layers of the table.
pub const LAYERS: u32 = 5;
/// Sample manager word, sample loader `(manager, key_pair, skip_pair)` and the slot binder
/// `(slot list, id)`. EMPIRICAL: `arm_sample_probe.py` (`SAMPLE_MANAGER`, `SAMPLE_LOADER`,
/// `SAMPLE_BIND`), the loader returned 0 "Sample is ok" in the Python run; the Rust run is
/// `tests/sample_layer_gate.rs`.
pub const SAMPLE_MANAGER: u32 = 0xC055_D9B0;
pub const SAMPLE_LOADER: u32 = 0xC01D_710C;
pub const SAMPLE_BIND: u32 = 0xC01E_5978;
/// SPI word read `(ctx, chan, cmd, out)` used by the voice update's wait loops (`0xC01E2974`,
/// `0xC01E3114`) and the words it returns in turn. ASSUMED: v1.66 only. The Python harness serves
/// the SPI registers from RAM and the loops see this cycle (`sample-voice-gate.md`); the Rust
/// device window returns 0, so the second loop (exit at 4 or 6) never ends while time stands still
/// inside the interrupt (`docs/research/golden-audio.md` s10).
pub const SPI_WORD_READ: u32 = 0xC001_1B60;
pub const SPI_CYCLE: [u32; 8] = [
    0,
    3,
    1,
    0x3F,
    0x10001,
    0x8000_0000,
    0x0F0F_0F0F,
    0xFFFF_FFFF,
];
/// Library entry and pool id of the stand-in sample. ASSUMED: the hash-to-file map is unknown;
/// a program's real sample id would confirm it.
pub const SAMPLE_ID: u32 = 1;
/// Sample device header: name bytes, type word at `0x68`, backup bytes from `NSMP` (`0x2C`) at
/// `0x74`. EMPIRICAL: `arm_sample_probe.py` `sample_device_image` (disassembly of `0xC0095C0C`).
pub const SAMPLE_HEADER: usize = 0x74;
pub const SAMPLE_TYPE_OFFSET: usize = 0x68;
pub const SAMPLE_TYPE_WORD: u32 = 0x6E73_6D70;
pub const NSMP_OFFSET: usize = 0x2C;
/// Directory fields the loader tests in the device directory `[device + 0x60]`. EMPIRICAL: same
/// script (`DIR_START`, `DIR_COUNT`, `DIR_VECTOR`).
const DIR_START: u32 = 0x10;
const DIR_COUNT: u32 = 0x14;
const DIR_VECTOR: u32 = 0x2C;
/// Scratch RAM above the settled heap for the directory entry and the key pair. ASSUMED free
/// (the Python harness uses the same addresses).
const DIR_SCRATCH: u32 = 0x90FE_0000;
const PAIR_SCRATCH: u32 = 0x90FF_0000;

/// What [`bind_samples`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleBindReport {
    /// Layers whose flag byte was 1 before the bind.
    pub layers: Vec<u32>,
    /// Return value of the sample loader (0 = "Sample is ok").
    pub load_status: u32,
    /// Slot 0 of each flagged layer after the bind.
    pub slot0: Vec<u32>,
}

/// The sample device file the loader reads: header, then the backup from `NSMP` on.
pub fn sample_device_image(nsmp: &[u8], name: &str) -> Vec<u8> {
    let mut head = vec![0u8; SAMPLE_HEADER];
    let raw = name.as_bytes();
    let n = raw.len().min(SAMPLE_TYPE_OFFSET);
    head[..n].copy_from_slice(&raw[..n]);
    head[SAMPLE_TYPE_OFFSET..SAMPLE_TYPE_OFFSET + 4]
        .copy_from_slice(&SAMPLE_TYPE_WORD.to_le_bytes());
    head.extend_from_slice(nsmp.get(NSMP_OFFSET..).unwrap_or(&[]));
    head
}

/// Layers of the table whose sample flag byte is 1.
pub fn flagged_layers(m: &mut Machine) -> Vec<u32> {
    (0..LAYERS)
        .filter(|l| {
            let obj = m.read32(LAYER_TABLE + 4 * l);
            obj != 0 && m.read32(obj + FLAG) & 0xFF == 1
        })
        .collect()
}

fn slot_list(m: &mut Machine, layer: u32) -> u32 {
    let obj = m.read32(LAYER_TABLE + 4 * layer);
    m.read32(obj + SLOT_LIST)
}

fn call(m: &mut Machine, what: &str, addr: u32, args: &[u32]) -> Result<u32, String> {
    let (r, stop) = m.call_preserving(addr, args, CALL_BUDGET);
    match stop {
        Stop::Until => Ok(r),
        s => Err(format!("{what} did not return: {s:?}")),
    }
}

/// Serves `nsmp` (an `.nsmp4` file, at least up to its header tables) as library entry
/// [`SAMPLE_ID`], runs the firmware's sample loader and binds the loaded object to every flagged
/// layer. `Err` when the manager or directory is missing or a call does not return. No flagged
/// layer is not an error: the report lists none and nothing is touched.
pub fn bind_samples(m: &mut Machine, nsmp: &[u8]) -> Result<SampleBindReport, String> {
    let layers = flagged_layers(m);
    if layers.is_empty() {
        return Ok(SampleBindReport {
            layers,
            load_status: 0,
            slot0: vec![],
        });
    }
    let manager = m.read32(SAMPLE_MANAGER);
    let device = m.read32(manager);
    let directory = if manager == 0 {
        0
    } else {
        m.read32(device + 0x60)
    };
    if directory == 0 {
        return Err("no sample manager or device directory (is the boot settled?)".into());
    }
    let image = sample_device_image(nsmp, "Sample");
    let block = m.read32(device + 0x10).max(1);
    let blocks = image.len().div_ceil(block as usize) as u16;
    let mut lib = m.library.take().unwrap_or_default();
    lib.files.insert(SAMPLE_ID, image);
    lib.kind = 0;
    lib.sample_descriptor = true;
    m.install_library_hooks(FILE_READ, DIR_LOOKUP);
    m.set_library(lib);
    // directory entry: u16 blocks, u16 0, u16 id (`0xC00961B0` reads it), vector[0] -> entry list
    let mut entry = [0u8; 0x40];
    entry[0..2].copy_from_slice(&blocks.to_le_bytes());
    entry[4..6].copy_from_slice(&(SAMPLE_ID as u16).to_le_bytes());
    m.write32(DIR_SCRATCH, DIR_SCRATCH + 0x100);
    m.bus.mem.write_bytes(DIR_SCRATCH + 0x100, &entry);
    let vector = m.read32(directory + DIR_VECTOR);
    m.write32(vector, DIR_SCRATCH);
    m.write32(directory + DIR_START, 0);
    m.write32(directory + DIR_COUNT, 1);
    // key pair `{0, id}` and skip pair `{0xFFFF, 0xFFFF}`
    m.write32(PAIR_SCRATCH, SAMPLE_ID << 16);
    m.write32(PAIR_SCRATCH + 4, 0xFFFF_FFFF);
    let load_status = call(
        m,
        "sample loader",
        SAMPLE_LOADER,
        &[manager, PAIR_SCRATCH, PAIR_SCRATCH + 4],
    )?;
    let mut slot0 = Vec::new();
    for l in &layers {
        let list = slot_list(m, *l);
        call(m, "slot binder", SAMPLE_BIND, &[list, SAMPLE_ID])?;
        slot0.push(m.read32(list));
    }
    Ok(SampleBindReport {
        layers,
        load_status,
        slot0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table entry, slot list and manager chain of a synthetic machine, the loader and binder
    /// replaced by a few ARM instructions. Test fixture only (the firmware is local, D20).
    fn machine(flag: u32) -> Machine {
        let mut m = Machine::new();
        m.bus.mem.map(0x9000_0000, 0x0100_0000);
        let (obj, list, mgr, dev, dir, vec) = (
            0x9000_1000u32,
            0x9000_2000u32,
            0x9000_3000u32,
            0x9000_4000u32,
            0x9000_5000u32,
            0x9000_6000u32,
        );
        m.write32(LAYER_TABLE, obj);
        m.write32(obj + FLAG, flag);
        m.write32(obj + SLOT_LIST, list);
        m.write32(SAMPLE_MANAGER, mgr);
        m.write32(mgr, dev);
        m.write32(dev + 0x60, dir);
        m.write32(dev + 0x10, 512);
        m.write32(dir + DIR_VECTOR, vec);
        // loader: mov r0,#0; bx lr. binder(list, id): str r1,[r0]; mov r0,#0; bx lr
        for (i, w) in [0xE3A0_0000u32, 0xE12F_FF1E].iter().enumerate() {
            m.write32(SAMPLE_LOADER + 4 * i as u32, *w);
        }
        for (i, w) in [0xE580_1000u32, 0xE3A0_0000, 0xE12F_FF1E]
            .iter()
            .enumerate()
        {
            m.write32(SAMPLE_BIND + 4 * i as u32, *w);
        }
        m.cpu.r[13] = 0x9000_F000;
        m
    }

    #[test]
    fn the_sample_image_has_the_name_the_type_word_and_the_body_from_nsmp() {
        let mut d = vec![0u8; 0x60];
        d[NSMP_OFFSET..NSMP_OFFSET + 4].copy_from_slice(b"NSMP");
        let img = sample_device_image(&d, "Sample");
        assert_eq!(&img[..6], b"Sample");
        assert_eq!(&img[0x68..0x6C], &SAMPLE_TYPE_WORD.to_le_bytes());
        assert_eq!(&img[SAMPLE_HEADER..SAMPLE_HEADER + 4], b"NSMP");
        assert_eq!(img.len(), SAMPLE_HEADER + 0x60 - NSMP_OFFSET);
    }

    #[test]
    fn a_flagged_layer_gets_the_sample_in_slot_zero_and_the_directory_is_set_up() {
        let mut m = machine(1);
        let mut d = vec![0u8; 0x60];
        d[NSMP_OFFSET..NSMP_OFFSET + 4].copy_from_slice(b"NSMP");
        let r = bind_samples(&mut m, &d).unwrap();
        assert_eq!(r.layers, vec![0]);
        assert_eq!(r.load_status, 0);
        assert_eq!(r.slot0, vec![SAMPLE_ID]);
        assert_eq!(m.read32(0x9000_5000 + DIR_COUNT), 1);
        assert_eq!(m.read32(0x9000_6000), DIR_SCRATCH);
        let lib = m.library.as_ref().unwrap();
        assert!(lib.sample_descriptor && lib.files.contains_key(&SAMPLE_ID));
        // key pair {0, 1}, skip pair {0xFFFF, 0xFFFF}
        assert_eq!(m.read32(PAIR_SCRATCH), 1 << 16);
    }

    #[test]
    fn no_flagged_layer_touches_nothing_and_a_missing_manager_is_an_error() {
        let mut m = machine(0);
        let r = bind_samples(&mut m, &[0; 64]).unwrap();
        assert!(r.layers.is_empty() && m.library.is_none());
        let mut m = machine(1);
        m.write32(SAMPLE_MANAGER, 0);
        assert!(bind_samples(&mut m, &[0; 64])
            .unwrap_err()
            .contains("no sample manager"));
    }
}
