//! Serve a piano library file to the booted `Arm0` and bind it to the core, the way the Python
//! harness does (`tools/arm_piano_load.py`, `docs/research/piano-sound-load.md` s1 and s2).
//!
//! The Rust boot has no storage model, so the firmware's sound pool stays empty and a note never
//! reaches the key path (`docs/research/a52-end-to-end.md`). [`bind_library`] installs a
//! [`Library`] on the two library functions, calls the manager's load op 1 for one entry and the
//! core's select method for it. It stands in for whatever makes the firmware itself do this on a
//! program recall, which is open (OQ49): the **caller** triggers the load and the select, not the
//! recalled program. File data is read by the caller at run time (D20), never embedded.

use nord_arm::machine::library::device_image;
use nord_arm::machine::{Hook, Machine};

/// File read and directory lookup of the sound library, the manager load method (`op 1` loads one
/// file) and the core select method, OS v1.66. EMPIRICAL: addresses from `piano-sound-load.md`
/// s1/s2 (disassembly and the Python run); on the Rust boot `arm_sound_probe --dir IMG --npno F`
/// prints the loader returning 0 and `[core+4]` set (`a52-library-bind.md` s1). Needs the local
/// images, so the unit tests use a synthetic machine at the same addresses.
pub const FILE_READ: u32 = 0xC009_4EA0;
pub const DIR_LOOKUP: u32 = 0xC009_6264;
pub const LOADER: u32 = 0xC00C_0444;
pub const SELECT: u32 = 0xC00A_AA58;
/// Program counters of the DSP serial-link GPIO poll (in `0xC006CCBC`) and of the voice-allocation
/// status poll (in `0xC00B64D8`). EMPIRICAL: read off the disassembly (`piano-sound-load.md` s3,
/// `tools/arm_piano_load.py`); checked by the note reaching voice start only with the two ready
/// hooks (`arm_sound_probe --npno`, `a52-library-bind.md` s1). The ready *model* those hooks apply
/// is ASSUMED (`Hook::GpioReady`, `Hook::StatusReady`).
pub const GPIO_POLL_PC: u32 = 0xC006_CD60;
pub const STATUS_POLL_PC: u32 = 0xC00B_658C;
/// Vtable word of the two sound manager objects (volume 0 and 1).
pub const MANAGER_VTABLE: u32 = 0xC02B_06D0;
/// The core object sits this far above manager 0. ASSUMED to hold in the Rust boot (the Python
/// layout; checked by `[core+4]` becoming non-zero after the select).
pub const CORE_FROM_MANAGER: u32 = 0x30;
/// Heap window scanned for the manager vtable.
pub const HEAP: std::ops::Range<u32> = 0x9000_0000..0x9100_0000;
/// Instruction budget of one call (the Python harness uses 20 million).
pub const CALL_BUDGET: u64 = 20_000_000;
/// Firmware piano object selected for a library bind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PianoLayer {
    /// First piano layer in the recalled program.
    #[default]
    A,
    /// Second piano layer in the recalled program.
    B,
}

/// EMPIRICAL: ARM piano core objects are separated by `0x176C0`; layer A uses core 0 and layer B
/// uses core 2 (`tools/arm_piano_bind.py::LAYER_CORE`, D230; confirmed by the Simple Tune layer-B
/// run). This maps a piano-layer bind to its actual firmware core object.
const PIANO_CORE_STRIDE: u32 = 0x176C0;

impl PianoLayer {
    fn core_offset(self) -> u32 {
        match self {
            Self::A => 0,
            Self::B => 2 * PIANO_CORE_STRIDE,
        }
    }
}

/// What [`bind_library`] saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindReport {
    pub manager: u32,
    pub core: u32,
    pub load_status: u32,
    pub select_result: u32,
    /// `[core + 4]` after the select: the bound sound object (0 = not bound).
    pub bound: u32,
}

/// Addresses of the sound managers (vtable hits in the heap window), at most `limit`.
pub fn find_managers(m: &mut Machine, limit: usize) -> Vec<u32> {
    HEAP.step_by(4)
        .filter(|a| m.read32(*a) == MANAGER_VTABLE)
        .take(limit)
        .collect()
}

/// Serves `npno` (the backup bytes of the `.npno` file) as library entry `entry` and runs load op 1
/// and select for it. `Err` when no manager exists or a call does not return.
pub fn bind_library(
    m: &mut Machine,
    npno: &[u8],
    entry: u32,
    kind: u32,
) -> Result<BindReport, String> {
    bind_library_with_options(m, npno, entry, kind, 0, true)
}

/// Serves and selects an entry with the firmware method's third argument. This argument is passed
/// to the binder; the loaded object's state chooses its layer. Existing entries and call records
/// are retained for a second select in the same machine.
pub fn bind_library_with_arg(
    m: &mut Machine,
    npno: &[u8],
    entry: u32,
    kind: u32,
    select_arg: u32,
) -> Result<BindReport, String> {
    bind_library_with_options(m, npno, entry, kind, select_arg, true)
}

/// Serves and selects an entry, optionally omitting the harness's assumed DSP-ready hooks.
pub fn bind_library_with_options(
    m: &mut Machine,
    npno: &[u8],
    entry: u32,
    kind: u32,
    select_arg: u32,
    dsp_ready: bool,
) -> Result<BindReport, String> {
    bind_library_for_layer(m, npno, entry, kind, PianoLayer::A, select_arg, dsp_ready)
}

/// Serves and binds a sound to the requested piano layer's core object.
pub fn bind_library_for_layer(
    m: &mut Machine,
    npno: &[u8],
    entry: u32,
    kind: u32,
    layer: PianoLayer,
    select_arg: u32,
    dsp_ready: bool,
) -> Result<BindReport, String> {
    let manager = *find_managers(m, 1)
        .first()
        .ok_or("no sound manager object found in the heap window")?;
    let mut lib = m.library.take().unwrap_or_default();
    lib.kind = kind;
    lib.files.insert(entry, device_image(npno, "Library.npno"));
    m.install_library_hooks(FILE_READ, DIR_LOOKUP);
    m.set_library(lib);
    if dsp_ready {
        m.add_hook(GPIO_POLL_PC, Hook::GpioReady);
        m.add_hook(STATUS_POLL_PC, Hook::StatusReady);
    }
    let (load_status, stop) = m.call_preserving(LOADER, &[manager, 1, entry], CALL_BUDGET);
    if stop != nord_arm::machine::Stop::Until {
        return Err(format!("loader did not return: {stop:?}"));
    }
    let core = manager
        .wrapping_add(CORE_FROM_MANAGER)
        .wrapping_add(layer.core_offset());
    let (select_result, stop) = m.call_preserving(SELECT, &[core, entry, select_arg], CALL_BUDGET);
    if stop != nord_arm::machine::Stop::Until {
        return Err(format!("select did not return: {stop:?}"));
    }
    Ok(BindReport {
        manager,
        core,
        load_status,
        select_result,
        bound: m.read32(core + 4),
    })
}

/// A machine with the two sound managers' vtable word, the library functions and the loader and
/// select methods replaced by a few ARM instructions, so `bind_library` runs without firmware.
/// Test fixture only (the firmware images are local-only, D20).
///
/// The loader calls the directory lookup then the file read for `entry`; select stores `entry` at
/// `[core + 4]`. Manager at `0x9000_0100`, lookup output at `0x9000_0400`, read buffer at
/// `0x9000_0500`. ASSUMED: the real methods are far larger; this only checks the wiring.
#[doc(hidden)]
pub fn synthetic_machine() -> Machine {
    fn bl(at: u32, to: u32) -> u32 {
        0xEB00_0000 | (to.wrapping_sub(at.wrapping_add(8)) >> 2) & 0x00FF_FFFF
    }
    let mut m = Machine::new();
    m.bus.mem.map(HEAP.start, HEAP.end - HEAP.start);
    m.write32(0x9000_0100, MANAGER_VTABLE);
    let code: [u32; 19] = [
        0xE92D_4030, // stmfd sp!,{r4,r5,lr}
        0xE1A0_4000, // mov r4,r0
        0xE1A0_5002, // mov r5,r2
        0xE1A0_1005, // mov r1,r5
        0xE59F_202C, // ldr r2,[pc,#0x2c] -> out
        bl(LOADER + 20, DIR_LOOKUP),
        0xE350_0000, // cmp r0,#0
        0x1A00_0007, // bne end
        0xE1A0_0004, // mov r0,r4
        0xE1A0_1005, // mov r1,r5
        0xE3A0_2000, // mov r2,#0
        0xE59F_3014, // ldr r3,[pc,#0x14] -> buf
        0xE3A0_C010, // mov r12,#16
        0xE52D_C004, // str r12,[sp,#-4]!
        bl(LOADER + 56, FILE_READ),
        0xE28D_D004, // add sp,sp,#4
        0xE8BD_8030, // end: ldmfd sp!,{r4,r5,pc}
        0x9000_0400,
        0x9000_0500,
    ];
    for (i, w) in code.iter().enumerate() {
        m.write32(LOADER + 4 * i as u32, *w);
    }
    // select(core, entry, arg): [core+4] = entry; [core+8] = arg; return 0
    for (i, w) in [0xE580_1004u32, 0xE580_2008, 0xE3A0_0000, 0xE1A0_F00E]
        .iter()
        .enumerate()
    {
        m.write32(SELECT + 4 * i as u32, *w);
    }
    m.cpu.r[13] = 0x9000_8000;
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_arm::machine::library::Library;
    use nord_arm::machine::library::{LibFn, DEVICE_HEADER};

    #[test]
    fn no_manager_in_an_empty_heap_is_an_error() {
        let mut m = Machine::new();
        m.bus.mem.map(HEAP.start, HEAP.end - HEAP.start);
        assert!(find_managers(&mut m, 2).is_empty());
        let e = bind_library(&mut m, &[0; 64], 1, 0).unwrap_err();
        assert!(e.contains("no sound manager"));
    }

    #[test]
    fn managers_are_found_by_their_vtable_word() {
        let mut m = Machine::new();
        m.bus.mem.map(HEAP.start, HEAP.end - HEAP.start);
        m.write32(0x9000_0100, MANAGER_VTABLE);
        m.write32(0x9000_0200, MANAGER_VTABLE);
        assert_eq!(find_managers(&mut m, 5), vec![0x9000_0100, 0x9000_0200]);
        assert_eq!(find_managers(&mut m, 1), vec![0x9000_0100]);
    }

    #[test]
    fn bind_library_wires_lookup_then_read_to_the_served_file_and_binds() {
        let mut m = synthetic_machine();
        let mut npno = vec![0u8; 0x60];
        npno[0x2C..0x30].copy_from_slice(b"CNSP");
        let r = bind_library(&mut m, &npno, 3, 0).unwrap();
        assert_eq!(
            r,
            BindReport {
                manager: 0x9000_0100,
                core: 0x9000_0130,
                load_status: 0,
                select_result: 0,
                bound: 3
            }
        );
        let lib = m.library.as_ref().expect("library stays installed");
        let which: Vec<_> = lib.calls.iter().map(|c| (c.which, c.ret)).collect();
        assert_eq!(which, vec![(LibFn::Lookup, 0), (LibFn::Read, 0)]);
        assert_eq!(lib.calls[1].stack0, 16);
        let size = (DEVICE_HEADER + 0x60 - 0x2C) as u32;
        assert_eq!(m.read32(0x9000_0400 + 0x10), size);
        assert_eq!(m.read32(0x9000_0500), u32::from_le_bytes(*b"Libr"));
    }

    #[test]
    fn a_second_select_keeps_the_loaded_entry_and_uses_the_method_argument() {
        let mut m = synthetic_machine();
        let mut first = vec![0u8; 0x60];
        first[0x2C..0x30].copy_from_slice(b"CNSP");
        let first_report = bind_library(&mut m, &first, 3, 0).unwrap();
        assert_eq!(first_report.bound, 3);

        let mut second = vec![0u8; 0x60];
        second[0x2C..0x30].copy_from_slice(b"CNSP");
        let second_report = bind_library_with_arg(&mut m, &second, 4, 0, 1).unwrap();
        assert_eq!(second_report.bound, 4);
        assert_eq!(m.read32(second_report.core + 4), 4);
        // the fixture select stores its third argument at [core+8]: r2 reached the method
        assert_eq!(m.read32(second_report.core + 8), 1);
        assert_eq!(m.library.as_ref().unwrap().files.len(), 2);
    }

    #[test]
    fn the_default_bind_passes_select_argument_zero_and_options_can_skip_the_ready_hooks() {
        let mut m = synthetic_machine();
        let mut npno = vec![0u8; 0x60];
        npno[0x2C..0x30].copy_from_slice(b"CNSP");
        let r = bind_library(&mut m, &npno, 3, 0).unwrap();
        assert_eq!(m.read32(r.core + 8), 0);
        let mut m = synthetic_machine();
        let r = bind_library_with_options(&mut m, &npno, 3, 0, 7, false).unwrap();
        assert_eq!(m.read32(r.core + 8), 7);
        assert!(!m.has_hook(GPIO_POLL_PC) && !m.has_hook(STATUS_POLL_PC));
    }

    #[test]
    fn the_fixture_loader_returns_one_for_an_entry_the_library_does_not_hold() {
        let mut m = synthetic_machine();
        m.install_library_hooks(FILE_READ, DIR_LOOKUP);
        m.set_library(Library::default());
        let (status, _) = m.call_preserving(LOADER, &[0x9000_0100, 1, 5], CALL_BUDGET);
        assert_eq!(status, 1);
        assert_eq!(m.library.as_ref().unwrap().missed, 1);
    }

    #[test]
    fn layer_b_selects_the_second_piano_core_object() {
        let mut m = synthetic_machine();
        let mut npno = vec![0u8; 0x60];
        npno[0x2C..0x30].copy_from_slice(b"CNSP");
        let r = bind_library_for_layer(&mut m, &npno, 7, 0, PianoLayer::B, 0, true).unwrap();
        assert_eq!(r.core, 0x9000_0130 + 2 * PIANO_CORE_STRIDE);
        assert_eq!(r.bound, 7);
    }
}
