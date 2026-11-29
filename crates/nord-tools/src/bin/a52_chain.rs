//! `a52_chain`: counters-only probe of the ARM side of the sound chain (bean `ns4-urg9`,
//! `docs/research/a52-end-to-end.md`). Boots `Arm0` from a `nord_lle::load` image directory (the
//! EEPROM there holds the recalled program), runs ticks, optionally sends one MIDI note, and reads
//! the sound-object state the piano key path depends on, plus message counts per DSP comm.
//! No DSP chip runs, no audio is produced, nothing is written.
//!
//! ```text
//! a52_chain --dir DIR [--ticks N] [--note-on TICK:NOTE:VEL]
//! ```
//!
//! Addresses are OS v1.66 heap objects found by `docs/research/piano-sound-load.md` (a settled
//! Python harness boot). ASSUMED to be the same in the Rust boot; the manager vtable word is read
//! first so a mismatch shows as `vtable` differing from `0xC02B06D0`.
use nord_arm::machine::Hook;
use nord_arm::machine::Machine;
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::load::read_dir;
use std::path::PathBuf;

/// Sound manager objects (volume 0 and 1) and their vtable word.
const MANAGERS: [u32; 2] = [0x90BF_53D0, 0x90BF_53E0];
/// The core object sits `CORE_FROM_MANAGER` above manager 0 (Python harness: `0x90BF5400` vs `0x90BF53D0`).
const CORE_FROM_MANAGER: u32 = 0x30;
const MANAGER_VTABLE: u32 = 0xC02B_06D0;
/// Functions of the sound chain counted by `Hook::Count` (entry addresses, OS v1.66,
/// `piano-sound-load.md` and `keydown-paths.md`; names are this note's labels).
const WATCH: [(u32, &str); 10] = [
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
];

/// `[core + 4 + 4 * layer]` is the bound sound object (core = manager 0 + `CORE_FROM_MANAGER`).
/// Pool object layout: id word and layer/state byte offsets, object stride.
const POOL_ID: u32 = 0x6420;
const POOL_STRIDE: u32 = 0x64D0;
/// Pool header: `[pool + 4]` = object count; object array pointer chain.
const POOL_COUNT: u32 = 4;
const POOL_ARRAY: [u32; 3] = [0x18, 0x20, 0x40];

/// What the probe reads from the ARM heap.
#[derive(Debug, Default, PartialEq, Eq)]
struct SoundState {
    /// `(manager, vtable, pool, storage)` per manager.
    managers: Vec<(u32, u32, u32, u32)>,
    /// Pool object count (`[pool + 4]`), objects with a non-zero id, first ids.
    pool_count: u32,
    pool_loaded: u32,
    first_ids: Vec<u32>,
    /// `[core + 4]` and `[core + 8]`: the bound sound objects of layer 0 and 1.
    bound: [u32; 2],
}

/// Reads the state through `rd` (an ARM word reader), so tests need no machine.
fn read_state(rd: &mut dyn FnMut(u32) -> u32, managers: [u32; 2]) -> SoundState {
    let mut s = SoundState::default();
    for m in managers {
        let (vt, pool, st) = (rd(m), rd(m + 4), rd(m + 8));
        s.managers.push((m, vt, pool, st));
    }
    let pool = s.managers[0].2;
    if s.managers[0].1 == MANAGER_VTABLE && pool != 0 {
        s.pool_count = rd(pool + POOL_COUNT).min(256);
        let mut p = pool;
        for off in POOL_ARRAY {
            p = rd(p + off);
        }
        for i in 0..s.pool_count {
            let id = rd(p.wrapping_add(i * POOL_STRIDE + POOL_ID));
            if id != 0 {
                s.pool_loaded += 1;
                if s.first_ids.len() < 4 {
                    s.first_ids.push(id);
                }
            }
        }
    }
    let core = managers[0].wrapping_add(CORE_FROM_MANAGER);
    s.bound = [rd(core + 4), rd(core + 8)];
    s
}

/// Addresses in `range` (word aligned) holding `needle`, at most `limit` of them, plus the total.
fn scan(
    rd: &mut dyn FnMut(u32) -> u32,
    range: std::ops::Range<u32>,
    needle: u32,
    limit: usize,
) -> (Vec<u32>, u32) {
    let (mut hits, mut total) = (Vec::new(), 0);
    for a in range.step_by(4) {
        if rd(a) == needle {
            total += 1;
            if hits.len() < limit {
                hits.push(a);
            }
        }
    }
    (hits, total)
}

/// ARM heap window scanned for the vtable words (`piano-sound-load.md`: objects live at `0x90...`).
const HEAP: std::ops::Range<u32> = 0x9000_0000..0x9100_0000;
/// Vtable word of one pool sound object.
const SOUND_VTABLE: u32 = 0xC02A_E808;

fn print_scan(rd: &mut dyn FnMut(u32) -> u32) {
    for (name, v) in [
        ("manager vtable", MANAGER_VTABLE),
        ("sound object vtable", SOUND_VTABLE),
    ] {
        let (h, n) = scan(rd, HEAP, v, 4);
        println!("  scan {name} {v:#010x}: {n} hits, first {h:x?}");
    }
}

/// The two manager objects found by their vtable word (heap addresses differ between boots), else
/// the Python harness addresses.
fn find_managers(rd: &mut dyn FnMut(u32) -> u32) -> [u32; 2] {
    let (h, _) = scan(rd, HEAP, MANAGER_VTABLE, 2);
    match h.as_slice() {
        [a, b] => [*a, *b],
        _ => MANAGERS,
    }
}

fn print_state(tag: &str, s: &SoundState) {
    println!("[{tag}]");
    for (m, vt, pool, st) in &s.managers {
        println!("  manager {m:#010x} vtable {vt:#010x} pool {pool:#010x} storage {st:#010x}");
    }
    println!(
        "  pool objects {} with id {} first ids {:x?}",
        s.pool_count, s.pool_loaded, s.first_ids
    );
    println!(
        "  [core+4] {:#010x}  [core+8] {:#010x}  => sound {}",
        s.bound[0],
        s.bound[1],
        if s.bound[0] != 0 { "BOUND" } else { "unbound" }
    );
}

fn count_by_comm(msgs: &[nord_arm::machine::grouper::Message], counts: &mut [u64; 8]) {
    for m in msgs {
        counts[usize::from(m.comm).min(7)] += 1;
    }
}

fn arg(args: &[String], k: &str) -> Option<String> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// `Arm0::boot` with a `Hook::Count` on every `WATCH` entry installed before the boot runs.
fn boot_counting(code: &[u8], sram: &[u8], eeprom: Option<&[u8]>) -> Result<Arm0, String> {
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
        m.add_hook(a, Hook::Count);
    }
    let mut idle = IdleStats::default();
    let (n, _, stop) = m.boot_system(BOOT_BUDGET, &mut idle);
    if stop != Stop::Until && stop != Stop::StopPc {
        return Err(format!("boot ended with {stop:?} at pc {:#x}", m.cpu.pc()));
    }
    Ok(Arm0::from_booted(m, n))
}

fn print_hits(m: &Machine) {
    println!("  watched calls (count, r0..r3 of the last call):");
    for (a, name) in WATCH {
        match m.hit_counts.get(&a) {
            Some((n, r)) => println!("    {a:#010x} {name}: {n} calls, last args {r:x?}"),
            None => println!("    {a:#010x} {name}: 0 calls"),
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(
        arg(args, "--dir").ok_or("usage: a52_chain --dir DIR [--ticks N] [--note-on T:N:V]")?,
    );
    let ticks: u64 = arg(args, "--ticks")
        .map_or(Ok(2000), |v| v.parse().map_err(|e| format!("--ticks: {e}")))?;
    let note: Option<Vec<u64>> = match arg(args, "--note-on") {
        Some(v) => Some(
            v.split(':')
                .map(|x| x.parse::<u64>().map_err(|e| format!("--note-on: {e}")))
                .collect::<Result<_, _>>()?,
        ),
        None => None,
    };
    if note
        .as_ref()
        .is_some_and(|n| n.len() != 3 || n[1] > 127 || n[2] > 127)
    {
        return Err("--note-on TICK:NOTE:VEL (data bytes 0..=127)".into());
    }
    let im = read_dir(&dir)?.arm.ok_or("no arm/ images in --dir")?;
    let mut arm = boot_counting(&im.code, &im.sram, im.eeprom.as_deref())?;
    println!(
        "ARM0 booted ({} virtual insns), eeprom {}",
        arm.boot_insns,
        if im.eeprom.is_some() { "yes" } else { "none" }
    );
    let mgrs = find_managers(&mut |a| arm.machine.read32(a));
    print_state(
        "after boot",
        &read_state(&mut |a| arm.machine.read32(a), mgrs),
    );
    print_scan(&mut |a| arm.machine.read32(a));
    let (mut counts, mut buf) = ([0u64; 8], Vec::new());
    for t in 0..ticks {
        if let Some(n) = note.as_ref().filter(|n| n[0] == t) {
            arm.midi(&[0x90, n[1] as u8, n[2] as u8]);
        }
        arm.tick()?;
        buf.clear();
        arm.take_messages(&mut buf);
        count_by_comm(&buf, &mut counts);
    }
    print_state(
        &format!("after {ticks} ticks"),
        &read_state(&mut |a| arm.machine.read32(a), mgrs),
    );
    print_scan(&mut |a| arm.machine.read32(a));
    print_hits(&arm.machine);
    println!("ARM to DSP messages per comm 0..7 (path 1 and 2): {counts:?}");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("a52_chain: {e}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn mem(words: &[(u32, u32)]) -> HashMap<u32, u32> {
        words.iter().copied().collect()
    }

    #[test]
    fn unbound_core_and_empty_pool_read_as_unbound() {
        let m = mem(&[
            (MANAGERS[0], MANAGER_VTABLE),
            (MANAGERS[0] + 4, 0x1000),
            (0x1000 + 4, 2),
        ]);
        let s = read_state(&mut |a| *m.get(&a).unwrap_or(&0), MANAGERS);
        assert_eq!(s.pool_count, 2);
        assert_eq!(s.pool_loaded, 0);
        assert_eq!(s.bound, [0, 0]);
    }

    #[test]
    fn loaded_pool_objects_and_bound_word_are_counted() {
        let (pool, a1, a2, arr) = (0x1000, 0x2000, 0x3000, 0x4000);
        let m = mem(&[
            (MANAGERS[0], MANAGER_VTABLE),
            (MANAGERS[0] + 4, pool),
            (pool + POOL_COUNT, 3),
            (pool + POOL_ARRAY[0], a1),
            (a1 + POOL_ARRAY[1], a2),
            (a2 + POOL_ARRAY[2], arr),
            (arr + POOL_ID, 1),
            (arr + POOL_STRIDE + POOL_ID, 0),
            (arr + 2 * POOL_STRIDE + POOL_ID, 5),
            (MANAGERS[0] + CORE_FROM_MANAGER + 4, arr),
        ]);
        let s = read_state(&mut |a| *m.get(&a).unwrap_or(&0), MANAGERS);
        assert_eq!((s.pool_count, s.pool_loaded), (3, 2));
        assert_eq!(s.first_ids, vec![1, 5]);
        assert_eq!(s.bound[0], arr);
    }

    #[test]
    fn scan_finds_aligned_hits_and_counts_all() {
        let m = mem(&[(0x10, 7), (0x20, 7), (0x30, 7)]);
        let (h, n) = scan(&mut |a| *m.get(&a).unwrap_or(&0), 0..0x40, 7, 2);
        assert_eq!((h, n), (vec![0x10, 0x20], 3));
    }

    #[test]
    fn wrong_vtable_skips_the_pool_walk() {
        let m = mem(&[
            (MANAGERS[0], 0x1234),
            (MANAGERS[0] + 4, 0x1000),
            (0x1000 + 4, 9),
        ]);
        let s = read_state(&mut |a| *m.get(&a).unwrap_or(&0), MANAGERS);
        assert_eq!(s.pool_count, 0);
    }

    #[test]
    fn counts_clamp_comm_and_args_parse() {
        let mut c = [0u64; 8];
        let msg = |comm| nord_arm::machine::grouper::Message {
            path: 1,
            comm,
            word1: 0,
            word2: 0,
            pc: 0,
        };
        count_by_comm(&[msg(1), msg(1), msg(9)], &mut c);
        assert_eq!((c[1], c[7]), (2, 1));
        let a = vec!["--ticks".to_string(), "5".to_string()];
        assert_eq!(arg(&a, "--ticks").as_deref(), Some("5"));
        assert!(run(&[]).is_err());
    }
}
