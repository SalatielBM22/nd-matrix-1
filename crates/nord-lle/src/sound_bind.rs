//! Serve a piano library file to the booted `Arm0` and bind it to the core, the way the Python
//! harness does (`tools/arm_piano_load.py`, `docs/research/piano-sound-load.md` s1 and s2).
//!
//! The Rust boot has no storage model, so the firmware's sound pool stays empty and a note never
//! reaches the key path (`docs/research/a52-end-to-end.md`). [`bind_library`] installs a
//! [`Library`] on the two library functions, calls the manager's load op 1 for one entry and the
//! core's select method for it. It stands in for whatever makes the firmware itself do this on a
//! program recall, which is open (OQ49): the **caller** triggers the load and the select, not the
//! recalled program. File data is read by the caller at run time (D20), never embedded.

use nord_arm::machine::library::{device_image, Library};
use nord_arm::machine::{Hook, Machine};

/// File read and directory lookup of the sound library, the manager load method (`op 1` loads one
/// file) and the core select method. VERIFIED for OS v1.66 by `piano-sound-load.md` s1/s2 (disassembly
/// and the Python run); the same addresses are used by the Rust boot (`arm_sound_probe` shows the
/// loader returning 0 and `[core+4]` set).
pub const FILE_READ: u32 = 0xC009_4EA0;
pub const DIR_LOOKUP: u32 = 0xC009_6264;
pub const LOADER: u32 = 0xC00C_0444;
pub const SELECT: u32 = 0xC00A_AA58;
/// Program counters of the DSP serial-link GPIO poll and of the voice-allocation status poll
/// (`piano-sound-load.md` s3, EMPIRICAL: disassembly of `0xC006CCBC` and `0xC00B64D8`). With them
/// modelled as ready (ASSUMED: the DSP answers at once) a note-on gets past the key path.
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
    let manager = *find_managers(m, 1)
        .first()
        .ok_or("no sound manager object found in the heap window")?;
    let mut lib = Library {
        kind,
        ..Library::default()
    };
    lib.files.insert(entry, device_image(npno, "Library.npno"));
    m.install_library_hooks(FILE_READ, DIR_LOOKUP);
    m.set_library(lib);
    m.add_hook(GPIO_POLL_PC, Hook::GpioReady);
    m.add_hook(STATUS_POLL_PC, Hook::StatusReady);
    let (load_status, stop) = m.call_preserving(LOADER, &[manager, 1, entry], CALL_BUDGET);
    if stop != nord_arm::machine::Stop::Until {
        return Err(format!("loader did not return: {stop:?}"));
    }
    let core = manager.wrapping_add(CORE_FROM_MANAGER);
    let (select_result, stop) = m.call_preserving(SELECT, &[core, entry, 0], CALL_BUDGET);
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
