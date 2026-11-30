//! `arm_sound_probe`: counters-only probe of the ARM side of the sound chain (bean `ns4-urg9`,
//! `docs/research/a52-end-to-end.md`). Boots `Arm0` from a `nord_lle::load` image directory (the
//! EEPROM there holds the recalled program), runs ticks, optionally sends one MIDI note, and reads
//! the sound-object state the piano key path depends on, plus message counts per DSP comm.
//! No DSP chip runs, no audio is produced, nothing is written.
//!
//! ```text
//! arm_sound_probe --dir DIR [--ticks N] [--note-on TICK:NOTE:VEL] [--msgs-after-note N]
//!                 [--second-npno FILE [--second-entry N] [--second-select-arg N]]
//! ```
//!
//! Addresses are OS v1.66 heap objects found by `docs/research/piano-sound-load.md` (a settled
//! Python harness boot). ASSUMED to be the same in the Rust boot; the manager vtable word is read
//! first so a mismatch shows as `vtable` differing from `0xC02B06D0`.
#[path = "arm_sound_probe/second.rs"]
mod second;
#[path = "arm_sound_probe/watch.rs"]
mod watch;
use nord_arm::machine::Machine;
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::load::read_dir;
use nord_lle::sound_bind::{bind_library, CORE_FROM_MANAGER, HEAP, MANAGER_VTABLE};
use std::path::PathBuf;
use watch::{
    hit_line, hook_for, install_smp_store_capture, message_line, object_info, smp_store_lines,
    WATCH,
};

/// Sound manager objects (volume 0 and 1) and their vtable word.
const MANAGERS: [u32; 2] = [0x90BF_53D0, 0x90BF_53E0];

/// `[core + 4 + 4 * layer]` is the bound sound object (core = manager 0 + `CORE_FROM_MANAGER`).
/// Pool object layout: id word and layer/state byte offsets, object stride.
const POOL_ID: u32 = 0x6420;
/// Id word of a pool object that holds no file (observed in the Rust boot, EMPIRICAL).
const UNLOADED: u32 = 0xFFFF_FFFF;
/// `[pool + 4]` = object count.
const POOL_COUNT: u32 = 4;

/// What the probe reads from the ARM heap.
#[derive(Debug, Default, PartialEq, Eq)]
struct SoundState {
    /// `(manager, vtable, pool, storage)` per manager.
    managers: Vec<(u32, u32, u32, u32)>,
    /// Pool object count (`[pool + 4]`), objects with a non-zero id, first ids.
    pool_count: u32,
    pool_loaded: u32,
    /// Objects whose id word is the sentinel `UNLOADED` and objects whose id word is 0.
    pool_sentinel: u32,
    pool_zero: u32,
    first_ids: Vec<u32>,
    /// `[core + 4]` and `[core + 8]`: the bound sound objects of layer 0 and 1.
    bound: [u32; 2],
}

/// Reads the state through `rd` (an ARM word reader), so tests need no machine.
fn read_state(rd: &mut dyn FnMut(u32) -> u32, managers: [u32; 2], objects: &[u32]) -> SoundState {
    let mut s = SoundState::default();
    for m in managers {
        let (vt, pool, st) = (rd(m), rd(m + 4), rd(m + 8));
        s.managers.push((m, vt, pool, st));
    }
    let pool = s.managers[0].2;
    if s.managers[0].1 == MANAGER_VTABLE && pool != 0 {
        s.pool_count = rd(pool + POOL_COUNT).min(256);
    }
    // The objects come from the vtable scan (heap layout differs between the Python harness and
    // the Rust boot, so no pointer chain is followed); an id word is `UNLOADED` until a load.
    for &o in objects {
        match rd(o.wrapping_add(POOL_ID)) {
            UNLOADED => s.pool_sentinel += 1,
            0 => s.pool_zero += 1,
            id => {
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

/// Addresses of the pool sound objects (vtable `SOUND_VTABLE`), at most 256.
fn find_objects(rd: &mut dyn FnMut(u32) -> u32) -> Vec<u32> {
    scan(rd, HEAP, SOUND_VTABLE, 256).0
}

fn print_state(tag: &str, s: &SoundState) {
    println!("[{tag}]");
    for (m, vt, pool, st) in &s.managers {
        println!("  manager {m:#010x} vtable {vt:#010x} pool {pool:#010x} storage {st:#010x}");
    }
    println!(
        "  pool count word {}; id word: {} unloaded (0xFFFFFFFF), {} zero, {} loaded, first ids {:x?}",
        s.pool_count, s.pool_sentinel, s.pool_zero, s.pool_loaded, s.first_ids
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

/// `Arm0::boot` with a `Hook::Count` at entry, call-site, and return PCs in `WATCH`. Return-site
/// counters record the firmware storage routines' actual `r0` result while executing normally.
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
        m.add_hook(a, hook_for(a));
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
        println!("    {}", hit_line(m, a, name));
    }
}

/// `--npno FILE [--entry N] [--kind K]`: the library file (read at run time, D20: never committed),
/// its entry id (default 1) and directory kind (default 0).
fn library(args: &[String]) -> Result<Option<(Vec<u8>, u32, u32)>, String> {
    let Some(p) = arg(args, "--npno") else {
        return Ok(None);
    };
    let num = |k: &str, d: u32| -> Result<u32, String> {
        arg(args, k).map_or(Ok(d), |v| v.parse().map_err(|e| format!("{k}: {e}")))
    };
    let raw = std::fs::read(&p).map_err(|e| format!("{p}: {e}"))?;
    Ok(Some((raw, num("--entry", 1)?, num("--kind", 0)?)))
}

fn print_library(m: &Machine) {
    let Some(l) = &m.library else { return };
    println!(
        "  served library: {} reads, {} lookups, {} served, {} not found; first calls (fn, r0..r3, stack0 -> ret):",
        l.reads, l.lookups, l.served, l.missed
    );
    for c in l.calls.iter().take(12) {
        println!(
            "    {:?} {:x?} {:x} -> {}",
            c.which, c.args, c.stack0, c.ret
        );
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(
        arg(args, "--dir")
            .ok_or("usage: arm_sound_probe --dir DIR [--ticks N] [--note-on T:N:V]")?,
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
    let objs = find_objects(&mut |a| arm.machine.read32(a));
    print_state(
        "after boot",
        &read_state(&mut |a| arm.machine.read32(a), mgrs, &objs),
    );
    print_scan(&mut |a| arm.machine.read32(a));
    if let Some((raw, entry, kind)) = library(args)? {
        let r = bind_library(&mut arm.machine, &raw, entry, kind)?;
        println!("bind_library entry {entry}: {r:x?}");
        let objs = find_objects(&mut |a| arm.machine.read32(a));
        print_state(
            "after load and select",
            &read_state(&mut |a| arm.machine.read32(a), mgrs, &objs),
        );
    }
    if let Some((path, entry, select_arg)) = second::parse(args)? {
        println!("{}", second::bind(&mut arm, &path, entry, select_arg)?);
        let objs = find_objects(&mut |a| arm.machine.read32(a));
        let st = read_state(&mut |a| arm.machine.read32(a), mgrs, &objs);
        print_state("after second select", &st);
    }
    install_smp_store_capture(&mut arm.machine);
    let msg_cap: usize = arg(args, "--msgs-after-note").map_or(Ok(0), |v| {
        v.parse().map_err(|e| format!("--msgs-after-note: {e}"))
    })?;
    let (mut counts, mut buf, mut after) = ([0u64; 8], Vec::new(), Vec::new());
    for t in 0..ticks {
        if let Some(n) = note.as_ref().filter(|n| n[0] == t) {
            arm.midi(&[0x90, n[1] as u8, n[2] as u8]);
        }
        arm.tick()?;
        buf.clear();
        arm.take_messages(&mut buf);
        count_by_comm(&buf, &mut counts);
        if let Some(n0) = note.as_ref().map(|n| n[0]).filter(|n0| t >= *n0) {
            let room = msg_cap.saturating_sub(after.len());
            after.extend(buf.iter().take(room).map(|m| message_line(t - n0, m)));
        }
    }
    print_state(
        &format!("after {ticks} ticks"),
        &read_state(&mut |a| arm.machine.read32(a), mgrs, &objs),
    );
    print_scan(&mut |a| arm.machine.read32(a));
    print_hits(&arm.machine);
    for line in smp_store_lines(&arm.machine) {
        println!("  {line}");
    }
    print_library(&arm.machine);
    let bound = arm
        .machine
        .read32(mgrs[0].wrapping_add(CORE_FROM_MANAGER) + 4);
    if bound != 0 {
        let i = object_info(&mut |a| arm.machine.read32(a), bound);
        println!("bound object {bound:#010x}: {i:x?}");
    }
    if !after.is_empty() {
        println!(
            "first {} ARM to DSP messages from the note-on:",
            after.len()
        );
        for l in &after {
            println!("{l}");
        }
    }
    println!(
        "ARM pc at the end: {:#010x}, lr {:#010x}",
        arm.machine.cpu.pc(),
        arm.machine.cpu.r[14]
    );
    println!("ARM to DSP messages per comm 0..7 (path 1 and 2): {counts:?}");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("arm_sound_probe: {e}");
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
    fn an_all_sentinel_pool_reads_as_unloaded_and_unbound() {
        let objs = [0x2000, 0x2000 + 0x64D0];
        let m = mem(&[
            (MANAGERS[0], MANAGER_VTABLE),
            (MANAGERS[0] + 4, 0x1000),
            (0x1000 + POOL_COUNT, 2),
            (objs[0] + POOL_ID, UNLOADED),
            (objs[1] + POOL_ID, UNLOADED),
        ]);
        let s = read_state(&mut |a| *m.get(&a).unwrap_or(&0), MANAGERS, &objs);
        assert_eq!((s.pool_count, s.pool_sentinel, s.pool_loaded), (2, 2, 0));
        assert_eq!(s.bound, [0, 0]);
    }

    #[test]
    fn positive_control_loaded_objects_and_a_bound_word_are_seen() {
        let objs = [0x2000, 0x3000, 0x4000];
        let m = mem(&[
            (MANAGERS[0], MANAGER_VTABLE),
            (MANAGERS[0] + 4, 0x1000),
            (0x1000 + POOL_COUNT, 3),
            (objs[0] + POOL_ID, 1),
            (objs[1] + POOL_ID, UNLOADED),
            (objs[2] + POOL_ID, 5),
            (MANAGERS[0] + CORE_FROM_MANAGER + 4, objs[0]),
        ]);
        let s = read_state(&mut |a| *m.get(&a).unwrap_or(&0), MANAGERS, &objs);
        assert_eq!((s.pool_loaded, s.pool_sentinel, s.pool_zero), (2, 1, 0));
        assert_eq!(s.first_ids, vec![1, 5]);
        assert_eq!(s.bound[0], objs[0]);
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
        let s = read_state(&mut |a| *m.get(&a).unwrap_or(&0), MANAGERS, &[]);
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
