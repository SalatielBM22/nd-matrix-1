//! What `arm_sound_probe` counts and how it reads the bound sound object: the watched functions of
//! the sound chain and the note-on path, the kind/flag words of a pool object, and the message
//! lines printed after a note-on (OQ50, `docs/research/a52-library-bind.md`).

use nord_arm::machine::grouper::Message;
use nord_arm::machine::{Hook, Machine};
use std::collections::BTreeMap;

/// Generic path-1 DSP writer and the four SMP post-stage gate words (OQ50).
pub const SMP_STORE_PC: u32 = 0xC006_2E10;
/// Generic float-to-DSP store helper, whose callsites select DSP words.
pub const SMP_STORE_HELPER_PC: u32 = 0xC001_FFE4;
/// SMP state-transition dispatcher that contains the gate-clear handlers.
pub const SMP_STATE_DISPATCH_PC: u32 = 0xC00A_BA1C;
const SMP_GATE_WORDS: [u32; 4] = [0x9403E, 0x94042, 0x94046, 0x9404A];

/// Hooks the generic writer after boot so caller traces stay below the bounded capture cap.
pub fn install_smp_store_capture(machine: &mut Machine) {
    machine.add_hook(SMP_STORE_PC, Hook::CaptureCall);
    machine.add_hook(SMP_STORE_HELPER_PC, Hook::CaptureCall);
    machine.add_hook(SMP_STATE_DISPATCH_PC, Hook::CaptureCall);
}

/// Counts `(address, value, caller)` tuples for writes to the SMP post-stage gates.
pub fn smp_gate_store_calls(machine: &Machine) -> BTreeMap<(u32, u32, u32), usize> {
    let mut calls = BTreeMap::new();
    for row in machine
        .call_captures
        .get(&SMP_STORE_PC)
        .into_iter()
        .flatten()
    {
        let [comm, address, value, lr] = *row;
        if comm == 4 && SMP_GATE_WORDS.contains(&address) {
            *calls
                .entry((address, value, lr.wrapping_sub(4)))
                .or_default() += 1;
        }
    }
    calls
}
use nord_lle::arm::Arm0;

/// Functions of the sound chain counted by `Hook::Count` (entry addresses, OS v1.66,
/// `piano-sound-load.md` s1 to s4, `tools/arm_keydown.py` and `keydown-paths.md`; names are this
/// note's labels). EMPIRICAL: the addresses come from those disassemblies and runs; the probe's
/// controls (note-on handler, key object) and the positive run with a served library show the hooks
/// fire. The last seven are the note-on path the Python flow reports in s3/s4.
pub const WATCH: [(u32, &str); 26] = [
    (0xC00B_64D8, "piano voice allocation"),
    (0xC006_CCBC, "serial send to the DSP (polls a GPIO bit)"),
    (
        0xC008_5630,
        "MIDI note-on handler (control: the note arrives)",
    ),
    (
        0xC00B_C7AC,
        "key object slot 3 (control: key object reached)",
    ),
    (0xC00C_0444, "loader dispatch(manager, op, ..)"),
    (0xC009_4EA0, "library file read"),
    (0xC009_6264, "library directory lookup"),
    (0xC00B_A74C, "loader op 4 (reset pool, scan volumes)"),
    (0xC00B_A1F8, "volume scan"),
    (0xC00B_A99C, "loader op 1 (load one file)"),
    (0xC00A_AA58, "core select(core, id, arg)"),
    (0xC00A_3988, "binder (stores [core+4])"),
    (0xC00B_6948, "key path DSP post (note on)"),
    (0xC00A_9274, "piano voice start"),
    (0xC00B_C8AC, "piano key event"),
    (0xC00A_D5CC, "piano voice frame"),
    (0xC00A_1EB4, "level method, class row 0xC02A1D20 (kind 4)"),
    (
        0xC00A_1D5C,
        "level method of another class row (Python: never)",
    ),
    (0xC00B_CB14, "kind test branch ([P+0x6424])"),
    (
        0xC00B_8784,
        "copy of the information block (flag [P+0x5F0E])",
    ),
    (0xC00B_8998, "write of the class kind byte"),
    (0xC00B_B4D4, "select caller: object update callback"),
    (
        0xC00B_B610,
        "select caller: object update callback (variant)",
    ),
    (0xC011_FDF8, "select caller: program-layer application"),
    (0xC009_642C, "firmware directory lookup return (r0=result)"),
    (0xC009_5004, "firmware file read return (r0=result)"),
];

/// Offsets in a pool sound object `P` (`piano-sound-load.md` s3/s4, EMPIRICAL): the kind word the
/// key path tests, the byte it is copied from, and the information block flag.
pub const KIND_WORD: u32 = 0x6424;
pub const KIND_BYTE: u32 = 0x5EA2;
pub const INFO_FLAG: u32 = 0x5F0E;

/// The kind/flag state of one bound object.
#[derive(Debug, PartialEq, Eq)]
pub struct ObjectInfo {
    pub kind_word: u32,
    pub kind_byte: u8,
    pub info_flag: u8,
}

fn byte(rd: &mut dyn FnMut(u32) -> u32, a: u32) -> u8 {
    (rd(a & !3) >> (8 * (a & 3))) as u8
}

/// Reads the kind word, kind byte and information flag of object `p`.
pub fn object_info(rd: &mut dyn FnMut(u32) -> u32, p: u32) -> ObjectInfo {
    ObjectInfo {
        kind_word: rd(p.wrapping_add(KIND_WORD)),
        kind_byte: byte(rd, p.wrapping_add(KIND_BYTE)),
        info_flag: byte(rd, p.wrapping_add(INFO_FLAG)),
    }
}

/// One line for a message seen `dt` ticks after the note-on.
pub fn message_line(dt: u64, m: &Message) -> String {
    format!(
        "  +{dt:>4} ticks comm {} path {} {:#010x} {:#010x} (pc {:#010x})",
        m.comm, m.path, m.word1, m.word2, m.pc
    )
}

/// Return sites in [`WATCH`] hooked with `Hook::Capture` (r0 at the epilogue) instead of
/// `Hook::Count`: the firmware directory lookup `0xC009642C` and file read `0xC0095004`.
/// ASSUMED single epilogues (not checked statically): a function with several exits would be
/// undercounted, so the return count is compared with the entry count in the report.
pub const CAPTURE_PCS: [u32; 2] = [0xC009_642C, 0xC009_5004];

/// The hook for a `WATCH` address.
pub fn hook_for(pc: u32) -> Hook {
    if CAPTURE_PCS.contains(&pc) {
        Hook::Capture
    } else {
        Hook::Count
    }
}

/// One report line for the watch address `pc`.
pub fn hit_line(m: &Machine, pc: u32, name: &str) -> String {
    if CAPTURE_PCS.contains(&pc) {
        let rows = m.return_captures.get(&pc).map_or(&[][..], Vec::as_slice);
        let values: std::collections::BTreeSet<u32> = rows.iter().map(|r| r[0]).collect();
        return format!(
            "{pc:#010x} {name}: {} returns, distinct r0 {values:x?}",
            rows.len()
        );
    }
    match m.hit_counts.get(&pc) {
        Some((n, r)) => format!("{pc:#010x} {name}: {n} calls, last args {r:x?}"),
        None => format!("{pc:#010x} {name}: 0 calls"),
    }
}

/// Report lines for the captured SMP gate stores, helper calls and state-dispatcher calls.
pub fn smp_store_lines(m: &Machine) -> Vec<String> {
    let mut lines: Vec<String> = smp_gate_store_calls(m)
        .into_iter()
        .map(|((address, value, caller), count)| {
            format!("SMP gate store DM({address:#x}) = {value:#010x}: {count} calls from {caller:#010x}")
        })
        .collect();
    for [address, value, _, lr] in m
        .call_captures
        .get(&SMP_STORE_HELPER_PC)
        .into_iter()
        .flatten()
    {
        if SMP_GATE_WORDS.contains(address) {
            lines.push(format!(
                "SMP store helper DM({address:#x}) value {value:#010x}, caller {:#010x}",
                lr.wrapping_sub(4)
            ));
        }
    }
    for [object, event, state, lr] in m
        .call_captures
        .get(&SMP_STATE_DISPATCH_PC)
        .into_iter()
        .flatten()
    {
        lines.push(format!(
            "SMP state dispatcher object {object:#010x}, event {event:#010x}, state {state:#010x}, caller {:#010x}",
            lr.wrapping_sub(4)
        ));
    }
    lines
}

/// `Arm0::boot` with a `Hook::Count` at entry, call-site, and return PCs in `WATCH`. Return-site
/// counters record the firmware storage routines' actual `r0` result while executing normally.
pub fn boot_counting(code: &[u8], sram: &[u8], eeprom: Option<&[u8]>) -> Result<Arm0, String> {
    use nord_arm::machine::idle::IdleStats;
    use nord_arm::machine::Stop;
    use nord_lle::arm::BOOT_BUDGET;
    let mut m = Machine::new();
    m.prepare_system(code, sram)
        .map_err(|s| format!("init array stopped: {}", m.stop_reason(s)))?;
    if let (Some(e), Some(i2c)) = (eeprom, m.bus.i2c.as_mut()) {
        i2c.load_image(e);
    }
    for (a, _) in WATCH {
        m.add_hook(a, hook_for(a));
    }
    let mut idle = IdleStats::default();
    let (n, _, stop) = m.boot_system(BOOT_BUDGET, &mut idle);
    if stop != Stop::Until && stop != Stop::StopPc {
        return Err(format!("boot ended with {stop:?} at pc {:#x}", m.cpu.pc()));
    }
    Ok(Arm0::from_booted(m, n))
}

pub fn print_hits(m: &Machine) {
    println!("  watched calls (count, r0..r3 of the last call):");
    for (a, name) in WATCH {
        println!("    {}", hit_line(m, a, name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn watch_addresses_are_unique_and_the_note_path_ones_are_present() {
        let mut a: Vec<u32> = WATCH.iter().map(|w| w.0).collect();
        a.sort_unstable();
        a.dedup();
        assert_eq!(a.len(), WATCH.len());
        for p in [0xC00B_C8AC, 0xC00A_D5CC, 0xC00A_1EB4, 0xC00B_CB14] {
            assert!(WATCH.iter().any(|w| w.0 == p), "{p:#x}");
        }
    }

    #[test]
    fn object_info_reads_the_kind_word_and_the_two_bytes_at_any_alignment() {
        let p = 0x1000;
        let mem: HashMap<u32, u32> = [
            (p + KIND_WORD, 4),
            ((p + KIND_BYTE) & !3, 0x0003_0000 | 0x0400_0000),
            ((p + INFO_FLAG) & !3, 0),
        ]
        .into_iter()
        .collect();
        let mut rd = |a: u32| mem.get(&a).copied().unwrap_or(0);
        let i = object_info(&mut rd, p);
        assert_eq!(i.kind_word, 4);
        assert_eq!(i.info_flag, 0);
        let want = (mem[&((p + KIND_BYTE) & !3)] >> (8 * ((p + KIND_BYTE) & 3))) as u8;
        assert_eq!(i.kind_byte, want);
    }

    #[test]
    fn message_line_shows_tick_comm_path_and_words() {
        let m = Message {
            path: 1,
            comm: 4,
            word1: 0x9000_0000,
            word2: 0x0399_2772,
            pc: 0xC006_CCBC,
            age: 0,
        };
        let l = message_line(3, &m);
        assert!(l.contains("comm 4 path 1 0x90000000 0x03992772"), "{l}");
        assert!(l.contains("+   3 ticks"), "{l}");
    }

    #[test]
    fn return_sites_capture_and_the_rest_count() {
        assert!(matches!(hook_for(0xC009_642C), Hook::Capture));
        assert!(matches!(hook_for(0xC009_5004), Hook::Capture));
        assert!(matches!(hook_for(0xC00B_64D8), Hook::Count));
        for pc in CAPTURE_PCS {
            assert!(WATCH.iter().any(|w| w.0 == pc), "{pc:#x}");
        }
    }

    #[test]
    fn hit_lines_show_counts_and_the_distinct_return_values() {
        let mut m = Machine::new();
        assert!(hit_line(&m, 0xC00B_64D8, "alloc").ends_with("0 calls"));
        m.hit_counts.insert(0xC00B_64D8, (3, [1, 2, 3, 4]));
        assert!(hit_line(&m, 0xC00B_64D8, "alloc").contains("3 calls"));
        m.return_captures
            .insert(0xC009_642C, vec![[0, 0, 0, 0], [0, 1, 0, 0], [1, 0, 0, 0]]);
        let l = hit_line(&m, 0xC009_642C, "lookup");
        assert!(l.contains("3 returns, distinct r0 {0, 1}"), "{l}");
        assert!(hit_line(&m, 0xC009_5004, "read").contains("0 returns"));
    }

    #[test]
    fn gate_store_calls_filter_comm_address_value_and_report_the_callsite() {
        let mut machine = Machine::new();
        machine.call_captures.insert(
            SMP_STORE_PC,
            vec![
                [4, 0x9403e, 0, 0xC001_0008],
                [4, 0x9403e, 0, 0xC001_0008],
                [4, 0x94042, 0x3f800000, 0xC002_0008],
                [1, 0x9403e, 0, 0xC003_0008],
            ],
        );
        assert_eq!(
            smp_gate_store_calls(&machine),
            BTreeMap::from([
                ((0x9403e, 0, 0xC001_0004), 2),
                ((0x94042, 0x3f800000, 0xC002_0004), 1),
            ])
        );
    }

    #[test]
    fn smp_store_lines_list_gate_stores_helper_calls_and_dispatcher_calls() {
        let mut m = Machine::new();
        m.call_captures
            .insert(SMP_STORE_PC, vec![[4, 0x9403e, 0, 0xC001_0008]]);
        m.call_captures.insert(
            SMP_STORE_HELPER_PC,
            vec![[0x9403e, 7, 0, 0xC002_0008], [0x1, 7, 0, 0]],
        );
        m.call_captures
            .insert(SMP_STATE_DISPATCH_PC, vec![[1, 2, 3, 0xC003_0008]]);
        let l = smp_store_lines(&m);
        assert_eq!(l.len(), 3, "{l:?}");
        assert!(
            l[0].contains("DM(0x9403e) = 0x00000000: 1 calls from 0xc0010004"),
            "{}",
            l[0]
        );
        assert!(
            l[1].contains("helper DM(0x9403e) value 0x00000007, caller 0xc0020004"),
            "{}",
            l[1]
        );
        assert!(
            l[2].contains("object 0x00000001, event 0x00000002, state 0x00000003"),
            "{}",
            l[2]
        );
        assert!(smp_store_lines(&Machine::new()).is_empty());
    }
}
