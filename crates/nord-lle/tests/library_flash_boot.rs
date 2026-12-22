//! The ARM boots against the real `.ns4b` library served as flash (`NS4_LLE_FLASH_IMAGE`,
//! `docs/research/lle-flash-reads.md`). Needs the local images (`NS4_LLE_DIR`, `arm/eeprom-sample.bin`
//! optional) and the archive; prints `SKIPPED` without them. The test asserts only what must hold
//! for any library (the boot reaches the main loop, flash init does not fail) and prints the
//! counters the research note quotes (`--nocapture`).

use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Hook, Stop};
use nord_lle::library_flash;

#[path = "library_flash_boot/probes.rs"]
mod probes;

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
/// Dispatcher of the main loop: `r1 = 5 * message id`, `r2` = dispatch table entry.
const DISPATCH_PC: u32 = 0xC00A_0334;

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
        // 0xC00A0334: `r1 = 5 * id` (the message id of the slot being dispatched, `add r1, r3,
        // r3 lsl 2` at 0xC00A032C ran), `r2 = fp + 12 * level` (the table entry), lr unused
        m.add_hook(DISPATCH_PC, Hook::CaptureCall);
        // 0xC00A0324 (`ldr r3, [r3]`, r3 = slot word 0 = descriptor pointer): r3, slot index r4,
        // ring r6, sp
        m.add_hook(0xC00A_0324, Hook::CaptureRegs([3, 4, 6, 13]));
        // 0xC00A0360 (the instruction after the observer's `blx`): r7 (list), r8 (next entry), r4, sp
        m.add_hook(0xC00A_0360, Hook::CaptureRegs([7, 8, 4, 13]));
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
    // kernel state at the end of the boot (see `NS4_FLASH_TICKLOG`): the level word is 0 in the
    // main thread; 2 with the flag and counter set means a deferred section is still open
    eprintln!("kernel state after boot: {}", probes::kernel_state(&mut m));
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
    // `NS4_FLASH_IRQ_TICK_STEP=N`: tick word counts per read inside an injected interrupt
    // (`Machine::irq_tick_step`, default 0 = frozen like every other run of this test). The
    // sample voice update waits on that word inside the timer handler (research note s3b).
    if let Some(n) = std::env::var("NS4_FLASH_IRQ_TICK_STEP")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        arm.machine.irq_tick_step = n;
    }
    let mut msgs: Vec<nord_arm::machine::system::Message> = Vec::new();
    // `NS4_FLASH_NOTE=60`: a note on (velocity 100) on channel 1 before the first tick
    if let Some(n) = std::env::var("NS4_FLASH_NOTE")
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
    {
        nord_lle::arm::ArmHost::midi(&mut arm, &[0x90, n & 0x7F, 100]);
    }
    let tick_log: u64 = std::env::var("NS4_FLASH_TICKLOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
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
                probes::report_listener_fault(&mut arm.machine);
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
        // `NS4_FLASH_TICKLOG=N`: the kernel state at the end of each of the first N ticks: pc,
        // CPSR, level `[0x8000C000]`, deferred-section flag `[0x8000C004]`, counter `[0x80001DB8]`
        if tick_log > t {
            eprintln!("tick {t}: {}", probes::kernel_state(&mut arm.machine));
        }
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
        probes::report_listener_fault(&mut arm.machine);
    }
    if !wwatch.is_empty() {
        eprintln!(
            "store census at the end (addr pc value count):\n{}",
            nord_lle::arm_wwatch::report(&mut arm.machine, &[])
        );
    }
    let r = nord_lle::arm::ArmHost::insns(&arm);
    eprintln!("ARM insns total {r}");
    // timer handlers abandoned at their 2,000,000 instruction cap (`Machine::irq_unfinished`): a
    // non-zero count means a kernel section stayed open (note s3b)
    eprintln!(
        "timer handlers not finished: {}",
        arm.machine.irq_unfinished
    );
    assert!(matches!(stop, Stop::StopPc | Stop::Until | Stop::Budget));
}
