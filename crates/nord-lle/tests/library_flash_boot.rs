//! The ARM boots against the real `.ns4b` library served as flash (`NS4_LLE_FLASH_IMAGE`,
//! `docs/research/lle-flash-reads.md`). Needs the local images (`NS4_LLE_DIR`, `arm/eeprom-sample.bin`
//! optional) and the archive; prints `SKIPPED` without them. The test asserts only what must hold
//! for any library (the boot reaches the main loop, flash init does not fail) and prints the
//! counters the research note quotes (`--nocapture`).

use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Hook, Stop};
use nord_lle::library_flash;

const INIT_FAIL: u32 = 0xC024_7F50;
/// The `e` window and the step word (`sy_pitch_writer.rs`, `sy-pitch-entry-writer.md`).
const E_WINDOW: std::ops::Range<u32> = 0x9354A..0x935EA;
/// ARM timer ticks run after the boot (`NS4_FLASH_TICKS`, default 3000).
fn ticks() -> u64 {
    std::env::var("NS4_FLASH_TICKS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000)
}
const NS4_BUDGET: u64 = 15_000_000_000;
const STEP_WORD: u32 = 0x9242D;

#[test]
fn the_arm_boots_with_the_library_served_as_flash_and_the_counters_are_reported() {
    let Some(dir) = std::env::var_os("NS4_LLE_DIR") else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set");
        return;
    };
    // without `NS4_LLE_FLASH_IMAGE` the run is the zeros baseline (a blank flash behind both chips)
    let path = library_flash::path_from_env();
    let rd = |f: &str| std::fs::read(std::path::Path::new(&dir).join("arm").join(f)).ok();
    let (Some(code), Some(sram)) = (rd("bank0_CODE.bin"), rd("bank0_SRAM.bin")) else {
        eprintln!("SKIPPED: images incomplete");
        return;
    };
    let mut m = nord_arm::machine::Machine::new();
    m.prepare_system(&code, &sram).expect("init array");
    if let Some(e) = rd("eeprom-sample.bin").or_else(|| rd("eeprom.bin")) {
        m.bus.i2c.as_mut().expect("i2c").load_image(&e);
    }
    m.bus.capture_real_ports();
    match &path {
        Some(p) => eprintln!(
            "{}",
            library_flash::install(&mut m, p).expect("library flash")
        ),
        None => {
            m.install_dsp_return();
            let r = m.dsp_return.as_mut().expect("dsp return");
            r.attach_flash(3, nord_arm::machine::flash_dev::FlashDevice::sy());
            r.attach_flash(4, nord_arm::machine::flash_dev::FlashDevice::smp());
            eprintln!("flash image: none (zeros baseline)");
        }
    }
    m.add_hook(m.layout.gpio_poll_pc, Hook::GpioReady);
    m.add_hook(INIT_FAIL, Hook::Count);
    // `NS4_FLASH_WWATCH=LO-HI`: census of the ARM stores into that window from the first boot
    // instruction (`arm_wwatch`, measurement only)
    let wwatch = std::env::var("NS4_FLASH_WWATCH")
        .ok()
        .and_then(|v| nord_lle::arm_wwatch::parse(&v).ok())
        .unwrap_or_default();
    if !wwatch.is_empty() {
        nord_lle::arm_wwatch::arm(&mut m, &wwatch);
    }
    // `NS4_FLASH_WATCH=1`: capture r0..r2 and lr at the listener loop of the main loop
    // (`0xC00A0354` loads the observer's vtable, `0xC00A035C` is the `blx`), see the note s3a
    if std::env::var_os("NS4_FLASH_WATCH").is_some() {
        m.add_hook(0xC00A_0354, Hook::CaptureCall);
        m.add_hook(0xC00A_035C, Hook::CaptureCall);
    }
    for pc in [
        m.layout.sound_loader,
        m.layout.sound_select,
        0xC01D_710C,
        m.layout.dir_lookup,
        m.layout.file_read,
    ] {
        m.add_hook(pc, Hook::Count);
    }
    let (n, _, stop) = m.boot_system(NS4_BUDGET, &mut IdleStats::default());
    eprintln!(
        "boot stop {stop:?} after {n} instructions, pc {:#x}",
        m.cpu.pc()
    );
    assert!(!m.hit_counts.contains_key(&INIT_FAIL), "flash init failed");
    for (name, pc) in [
        ("sound_loader", m.layout.sound_loader),
        ("sound_select", m.layout.sound_select),
        ("sample_loader", 0xC01D_710C),
        ("dir_lookup", m.layout.dir_lookup),
        ("file_read", m.layout.file_read),
    ] {
        eprintln!(
            "hits {name} {pc:#x}: {}",
            m.hit_counts.get(&pc).map_or(0, |h| h.0)
        );
    }
    let r = m.dsp_return.as_ref().expect("dsp return");
    eprintln!("served words {}, checksum jobs {}", r.served, r.cks_jobs);
    for chip in [3u32, 4] {
        let d = &r.flash[&chip];
        eprintln!(
            "chip {chip}: reads array/query/autoselect {:?}, max flash word read {:#x}",
            d.reads, d.max_read
        );
    }
    // after the boot: run the main loop for TICKS timer ticks and keep every ARM to DSP message
    eprintln!(
        "sample layers flagged by the program: {:?}",
        nord_lle::sample_bind::flagged_layers(&mut m)
    );
    let boot_msgs = m.bus.messages.len();
    let mut arm = nord_lle::arm::Arm0::from_booted(m, n);
    let mut msgs: Vec<nord_arm::machine::system::Message> = Vec::new();
    // `NS4_FLASH_NOTE=60`: a note on (velocity 100) on channel 1 before the first tick
    if let Some(n) = std::env::var("NS4_FLASH_NOTE")
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
    {
        nord_lle::arm::ArmHost::midi(&mut arm, &[0x90, n & 0x7F, 100]);
    }
    for t in 0..ticks() {
        if let Err(e) = nord_lle::arm::ArmHost::tick(&mut arm) {
            let c = &arm.machine.cpu;
            eprintln!(
                "ARM FAULT at tick {t}: {e}; lr {:#x} sp {:#x} r0..r3 {:#x?}",
                c.r[14],
                c.r[13],
                &c.r[0..4]
            );
            if std::env::var_os("NS4_FLASH_WATCH").is_some() {
                report_listener_fault(&mut arm.machine);
            }
            if !wwatch.is_empty() {
                eprintln!(
                    "store census (addr pc value count):\n{}",
                    nord_lle::arm_wwatch::report(&mut arm.machine, &[])
                );
            }
            break;
        }
        nord_lle::arm::ArmHost::take_messages(&mut arm, &mut msgs);
    }
    let by_chip = |c: u8| msgs.iter().filter(|x| x.comm == c).count();
    eprintln!(
        "boot messages {boot_msgs}; {} ticks: {} messages (chip 3: {}, chip 4: {})",
        ticks(),
        msgs.len(),
        by_chip(3),
        by_chip(4)
    );
    let hits = |lo: u32, hi: u32| {
        msgs.iter()
            .filter(|x| x.comm == 3 && (lo..hi).contains(&x.word1))
            .count()
    };
    eprintln!(
        "chip 3 messages in the e window {:#x}..{:#x}: {}, step word {STEP_WORD:#x}: {}",
        E_WINDOW.start,
        E_WINDOW.end,
        hits(E_WINDOW.start, E_WINDOW.end),
        hits(STEP_WORD, STEP_WORD + 1)
    );
    for x in msgs
        .iter()
        .filter(|x| x.comm == 3 && (E_WINDOW.contains(&x.word1) || x.word1 == STEP_WORD))
        .take(40)
    {
        eprintln!(
            "e/step write: pc {:#x} addr {:#x} value {:#x}",
            x.pc, x.word1, x.word2
        );
    }
    // chip 3 stores by (pc, address page of 0x100 words): where the SY table traffic comes from
    let mut hist = std::collections::BTreeMap::new();
    for x in msgs.iter().filter(|x| x.comm == 3) {
        *hist.entry((x.pc, x.word1 >> 8)).or_insert(0u32) += 1;
    }
    for ((pc, page), c) in &hist {
        eprintln!("sy store pc {pc:#x} page {:#x}00: {c}", page);
    }
    // `NS4_FLASH_SHOW_PCS=0xc01d4440,...`: print the chip 3 stores of those ARM pcs (first 80)
    let show: Vec<u32> = std::env::var("NS4_FLASH_SHOW_PCS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|t| u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok())
        .collect();
    for x in msgs
        .iter()
        .filter(|x| x.comm == 3 && show.contains(&x.pc))
        .take(80)
    {
        eprintln!(
            "show pc {:#x} path {} addr {:#x} value {:#x}",
            x.pc, x.path, x.word1, x.word2
        );
    }
    if std::env::var_os("NS4_FLASH_WATCH").is_some() {
        report_listener_fault(&mut arm.machine);
    }
    let r = nord_lle::arm::ArmHost::insns(&arm);
    eprintln!("ARM insns total {r}");
    assert!(matches!(stop, Stop::StopPc | Stop::Until | Stop::Budget));
}

/// Prints the last captured listener calls and the words around the failing list slot.
fn report_listener_fault(m: &mut nord_arm::machine::Machine) {
    for pc in [0xC00A_0354u32, 0xC00A_035C] {
        let rows = m.call_captures.get(&pc).cloned().unwrap_or_default();
        eprintln!(
            "captures at {pc:#x}: {} (last 6 of r0 r1 r2 lr)",
            rows.len()
        );
        for r in rows.iter().rev().take(6).rev() {
            eprintln!("  {:#x?}", r);
        }
    }
    if let Some(rows) = m.call_captures.get(&0xC00A_0354) {
        let r0s: Vec<String> = rows.iter().map(|r| format!("{:#x}", r[0])).collect();
        eprintln!("listener r0 sequence: {}", r0s.join(" "));
    }
    // the table slot the loop took `r7` from: `ldr r7, [fp, r2, lsl #2]` at 0xC00A0320
    let (fp, r7v) = (m.cpu.r[11], m.cpu.r[7]);
    eprintln!("fp {fp:#x}, r2 {:#x}, sp {:#x}", m.cpu.r[2], m.cpu.r[13]);
    for k in 0..0x2000u32 {
        let a = fp.wrapping_sub(0x4000).wrapping_add(k * 4);
        if m.read32(a) == r7v {
            eprintln!(
                "slot holding r7: {a:#x} (fp {fp:#x} {:+#x})",
                i64::from(a) - i64::from(fp)
            );
        }
    }
    let (r4, r7, r8) = (m.cpu.r[4], m.cpu.r[7], m.cpu.r[8]);
    eprintln!("r4 {r4:#x} r7 {r7:#x} r8 {r8:#x}");
    for k in -4i32..4 {
        let a = r8.wrapping_add((k * 4) as u32);
        let o = m.read32(a);
        eprintln!(
            "  [r8{k:+}*4 = {a:#x}] = {o:#x}  -> [{o:#x}] = {:#x}",
            m.read32(o)
        );
    }
}
