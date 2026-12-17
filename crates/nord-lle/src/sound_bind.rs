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
/// file) and the core select method (OS v1.66 reference addresses; runtime code reads `m.layout`).
pub const FILE_READ: u32 = nord_arm::machine::layout::Layout::V166.file_read;
pub const DIR_LOOKUP: u32 = nord_arm::machine::layout::Layout::V166.dir_lookup;
pub const LOADER: u32 = nord_arm::machine::layout::Layout::V166.sound_loader;
pub const SELECT: u32 = nord_arm::machine::layout::Layout::V166.sound_select;
/// Program counters of the DSP serial-link GPIO poll and of the voice-allocation status poll
/// (OS v1.66 reference addresses; runtime code reads `m.layout`).
pub const GPIO_POLL_PC: u32 = nord_arm::machine::layout::Layout::V166.gpio_poll_pc;
pub const STATUS_POLL_PC: u32 = nord_arm::machine::layout::Layout::V166.status_poll_pc;
/// Vtable word of the two sound manager objects (OS v1.66 reference; runtime code reads `m.layout`).
pub const MANAGER_VTABLE: u32 = nord_arm::machine::layout::Layout::V166.sound_manager_vtable;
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

struct SoundBindAddrs {
    file_read: u32,
    dir_lookup: u32,
    sound_loader: u32,
    sound_select: u32,
    gpio_poll_pc: u32,
    status_poll_pc: u32,
    sound_manager_vtable: u32,
}

fn require_addr(name: &str, v: u32) -> Result<u32, String> {
    if v == 0 {
        Err(format!("missing layout address: {name}"))
    } else {
        Ok(v)
    }
}

fn sound_addrs(layout: &nord_arm::machine::layout::Layout) -> Result<SoundBindAddrs, String> {
    Ok(SoundBindAddrs {
        file_read: require_addr("file_read", layout.file_read)?,
        dir_lookup: require_addr("dir_lookup", layout.dir_lookup)?,
        sound_loader: require_addr("sound_loader", layout.sound_loader)?,
        sound_select: require_addr("sound_select", layout.sound_select)?,
        gpio_poll_pc: require_addr("gpio_poll_pc", layout.gpio_poll_pc)?,
        status_poll_pc: require_addr("status_poll_pc", layout.status_poll_pc)?,
        sound_manager_vtable: require_addr("sound_manager_vtable", layout.sound_manager_vtable)?,
    })
}

/// Addresses of the sound managers (vtable hits in the heap window), at most `limit`.
pub fn find_managers(m: &mut Machine, limit: usize) -> Vec<u32> {
    let vtable = m.layout.sound_manager_vtable;
    if vtable == 0 {
        return Vec::new();
    }
    HEAP.step_by(4)
        .filter(|a| m.read32(*a) == vtable)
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
    let addrs = sound_addrs(&m.layout)?;
    let _ = addrs.sound_manager_vtable;
    let manager = *find_managers(m, 1)
        .first()
        .ok_or("no sound manager object found in the heap window")?;
    let mut lib = m.library.take().unwrap_or_default();
    lib.kind = kind;
    lib.files.insert(entry, device_image(npno, "Library.npno"));
    m.install_library_hooks(addrs.file_read, addrs.dir_lookup);
    m.set_library(lib);
    if dsp_ready {
        m.add_hook(addrs.gpio_poll_pc, Hook::GpioReady);
        m.add_hook(addrs.status_poll_pc, Hook::StatusReady);
    }
    let (load_status, stop) =
        m.call_preserving(addrs.sound_loader, &[manager, 1, entry], CALL_BUDGET);
    if stop != nord_arm::machine::Stop::Until {
        return Err(format!("loader did not return: {stop:?}"));
    }
    let core = manager
        .wrapping_add(CORE_FROM_MANAGER)
        .wrapping_add(layer.core_offset());
    let (select_result, stop) =
        m.call_preserving(addrs.sound_select, &[core, entry, select_arg], CALL_BUDGET);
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

/// Build a synthetic machine whose loader/select/library stubs live at `m.layout.*`.
pub fn synthetic_machine_with_layout(layout: nord_arm::machine::layout::Layout) -> Machine {
    fn bl(at: u32, to: u32) -> u32 {
        0xEB00_0000 | (to.wrapping_sub(at.wrapping_add(8)) >> 2) & 0x00FF_FFFF
    }
    let mut m = Machine::new();
    m.layout = layout;
    m.bus.mem.map(HEAP.start, HEAP.end - HEAP.start);
    m.write32(0x9000_0100, layout.sound_manager_vtable);
    let code: [u32; 19] = [
        0xE92D_4030, // stmfd sp!,{r4,r5,lr}
        0xE1A0_4000, // mov r4,r0
        0xE1A0_5002, // mov r5,r2
        0xE1A0_1005, // mov r1,r5
        0xE59F_202C, // ldr r2,[pc,#0x2c] -> out
        bl(layout.sound_loader + 20, layout.dir_lookup),
        0xE350_0000, // cmp r0,#0
        0x1A00_0007, // bne end
        0xE1A0_0004, // mov r0,r4
        0xE1A0_1005, // mov r1,r5
        0xE3A0_2000, // mov r2,#0
        0xE59F_3014, // ldr r3,[pc,#0x14] -> buf
        0xE3A0_C010, // mov r12,#16
        0xE52D_C004, // str r12,[sp,#-4]!
        bl(layout.sound_loader + 56, layout.file_read),
        0xE28D_D004, // add sp,sp,#4
        0xE8BD_8030, // end: ldmfd sp!,{r4,r5,pc}
        0x9000_0400,
        0x9000_0500,
    ];
    for (i, w) in code.iter().enumerate() {
        m.write32(layout.sound_loader + 4 * i as u32, *w);
    }
    // select(core, entry, arg): [core+4] = entry; [core+8] = arg; return 0
    for (i, w) in [0xE580_1004u32, 0xE580_2008, 0xE3A0_0000, 0xE1A0_F00E]
        .iter()
        .enumerate()
    {
        m.write32(layout.sound_select + 4 * i as u32, *w);
    }
    m.cpu.r[13] = 0x9000_8000;
    m
}

/// A machine with the two sound managers' vtable word, the library functions and the loader and
/// select methods replaced by a few ARM instructions, so `bind_library` runs without firmware.
/// Test fixture only (the firmware images are local-only, D20).
#[doc(hidden)]
pub fn synthetic_machine() -> Machine {
    synthetic_machine_with_layout(nord_arm::machine::layout::Layout::V166)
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

    #[test]
    fn missing_layout_anchor_fails_loudly_naming_the_field() {
        for field in [
            "file_read",
            "dir_lookup",
            "sound_loader",
            "sound_select",
            "gpio_poll_pc",
            "status_poll_pc",
            "sound_manager_vtable",
        ] {
            let mut m = synthetic_machine();
            assert!(m.layout.set(field, 0));
            let err = bind_library(&mut m, &[0; 64], 1, 0).unwrap_err();
            assert!(
                err.contains(field),
                "expected missing {field} error, got: {err}"
            );
        }
    }

    #[test]
    fn bind_library_follows_shifted_layout_addresses() {
        let mut m = synthetic_machine_with_layout(nord_arm::machine::layout::Layout::V168);
        let mut npno = vec![0u8; 0x60];
        npno[0x2C..0x30].copy_from_slice(b"CNSP");
        let r = bind_library(&mut m, &npno, 9, 0).unwrap();
        assert_eq!(r.bound, 9);
        assert!(m.has_hook(nord_arm::machine::layout::Layout::V168.gpio_poll_pc));
        assert!(m.has_hook(nord_arm::machine::layout::Layout::V168.status_poll_pc));
    }

    #[test]
    fn real_images_boot_and_bind_with_discovered_sound_layout() {
        let cases = [
            ("NS4_ARM_CODE_166", "NS4_ARM_SRAM_166"),
            ("NS4_ARM_CODE_168", "NS4_ARM_SRAM_168"),
        ];
        for (code_env, sram_env) in cases {
            let (Ok(code_p), Ok(sram_p)) = (std::env::var(code_env), std::env::var(sram_env))
            else {
                eprintln!("SKIPPED: {code_env} / {sram_env} not set");
                continue;
            };
            let (Ok(code), Ok(sram)) = (std::fs::read(&code_p), std::fs::read(&sram_p)) else {
                eprintln!("SKIPPED: {code_p} or {sram_p} unreadable");
                continue;
            };
            let mut m = Machine::new();
            m.prepare_system(&code, &sram).expect("prepare_system");
            let (_, _, stop) = m.boot_system(
                1_500_000_000,
                &mut nord_arm::machine::idle::IdleStats::default(),
            );
            assert_eq!(stop, nord_arm::machine::Stop::StopPc);
            assert!(
                !find_managers(&mut m, 2).is_empty(),
                "{code_env}: sound manager not found"
            );
            let mut npno = vec![0u8; 0x60];
            npno[0x2C..0x30].copy_from_slice(b"CNSP");
            let r = bind_library(&mut m, &npno, 1, 0).expect("bind_library");
            assert_eq!(r.load_status, 0, "{code_env}: load_status");
            let calls = &m.library.as_ref().expect("library installed").calls;
            assert!(
                calls
                    .iter()
                    .any(|c| c.which == nord_arm::machine::library::LibFn::Lookup),
                "{code_env}: dir_lookup was not called"
            );
            assert!(
                calls
                    .iter()
                    .any(|c| c.which == nord_arm::machine::library::LibFn::Read),
                "{code_env}: file_read was not called"
            );
        }
    }
}
