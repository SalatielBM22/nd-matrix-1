//! ARM0 tiers through the engine on a synthetic program that stores into its own code page and
//! takes a timer interrupt every tick, plus the real-firmware comparison (skips without images).

use crate::arm::{Arm0, ArmHost, FakeArm};
use crate::engine::{LleEngine, Precision};
use crate::telemetry::LleTierTelemetry;
use crate::tier_tests::{drive, switch, Action};
use crate::tiers::{ArmTier, EngineTiers, SharcTier};
use nord_arm::machine::system::Message;
use nord_arm::machine::Machine;
use nord_core::lle_io::{link, LleEvent, LleInput};

// ---- ARM0 on a synthetic program, with a store into the program's own code page ------------

pub(crate) const ARM_CODE: u32 = 0xC000_0000;

/// Phase 1 calls the routine at `+0x40` 100 times, then a `str` patches its first instruction
/// (`add r2,r2,#1` becomes `add r2,r2,#7`, in the page the loops run from), phase 2 calls it 100
/// times more, then `b .`. r2 ends at 100 + 700 only if the patch took effect.
pub(crate) fn self_modifying_program() -> Vec<u32> {
    let mut w = vec![0u32; 0x18];
    w[0x00] = 0xE59F_1030; // ldr r1,[pc,#0x30]  ; &routine
    w[0x01] = 0xE59F_3030; // ldr r3,[pc,#0x30]  ; patched instruction
    w[0x02] = 0xE3A0_4000; // mov r4,#0
    w[0x03] = 0xEB00_000B; // loop1: bl routine
    w[0x04] = 0xE284_4001; // add r4,r4,#1
    w[0x05] = 0xE354_0064; // cmp r4,#100
    w[0x06] = 0x1AFF_FFFB; // bne loop1
    w[0x07] = 0xE581_3000; // str r3,[r1]        ; the write into the code page
    w[0x08] = 0xE3A0_4000; // mov r4,#0
    w[0x09] = 0xEB00_0005; // loop2: bl routine
    w[0x0A] = 0xE284_4001; // add r4,r4,#1
    w[0x0B] = 0xE354_0064; // cmp r4,#100
    w[0x0C] = 0x1AFF_FFFB; // bne loop2
    w[0x0D] = 0xEAFF_FFFE; // b .
    w[0x0E] = ARM_CODE + 0x40; // &routine
    w[0x0F] = 0xE282_2007; // add r2,r2,#7
    w[0x10] = 0xE282_2001; // routine: add r2,r2,#1
    w[0x11] = 0xE12F_FF1E; // bx lr
                           // the timer interrupt handler (`irq_handler`): counts its calls in a word of another page
    w[0x12] = 0xE59F_500C; // ldr r5,[pc,#0xC]   ; &counter
    w[0x13] = 0xE595_6000; // ldr r6,[r5]
    w[0x14] = 0xE286_6001; // add r6,r6,#1
    w[0x15] = 0xE585_6000; // str r6,[r5]
    w[0x16] = 0xE12F_FF1E; // bx lr
    w[0x17] = COUNTER;
    w
}

/// Where the interrupt handler counts, outside the code page.
const COUNTER: u32 = ARM_CODE + 0x1000;

fn arm_machine() -> Machine {
    let mut m = Machine::new();
    for (i, w) in self_modifying_program().iter().enumerate() {
        m.bus.mem.write32(ARM_CODE + 4 * i as u32, *w);
    }
    m.cpu.r[15] = ARM_CODE;
    let slot = m.layout.irq_table + 4 * nord_arm::machine::boot::TIMER_IRQ;
    m.bus.mem.write32(slot, ARM_CODE + 0x48);
    m
}

fn arm_engine(hot: u16) -> LleEngine<Arm0> {
    let mut arm = Arm0::from_booted(arm_machine(), 0);
    arm.tick_insns = 5_000;
    arm.sb.cfg.hot = hot;
    LleEngine::new(arm, vec![], vec![], Precision::Exact).unwrap()
}

#[test]
fn the_synthetic_arm_program_patches_itself_in_the_baseline() {
    // the program lives at 0xC0000000 and the first tick runs all of it
    let mut e = arm_engine(0);
    e.step().unwrap();
    assert_eq!(
        e.arm.machine.cpu.r[2],
        100 + 700,
        "the stored instruction was executed"
    );
    assert_eq!(e.arm.machine.cpu.r[4], 100);
    e.run_ticks(2).unwrap();
    assert_eq!(
        e.arm.machine.bus.mem.read32(COUNTER),
        3,
        "the timer interrupt handler ran once per tick"
    );
}

#[test]
fn an_arm_write_into_its_own_code_page_leaves_every_arm_tier_exact() {
    let ticks = 6u64;
    let mut base = arm_engine(0);
    let want = drive(&mut base, ticks, 2, vec![]);
    for arm in [ArmTier::Superblock, ArmTier::Native] {
        let tiers = EngineTiers {
            arm,
            sharc: SharcTier::Interp,
        };
        if tiers.check().is_err() {
            continue;
        }
        // hot = 0 builds a trace at the first dispatch, 3 only after the loops warmed up
        for hot in [0u16, 3] {
            let mut e = arm_engine(hot);
            e.set_tiers(tiers).unwrap();
            e.arm.sb.cfg.hot = hot;
            assert_eq!(drive(&mut e, ticks, 2, vec![]), want, "{tiers} hot {hot}");
            assert_eq!(e.arm.machine.cpu.r[2], 800);
            let s = e.arm.tier_stats().unwrap();
            assert!(
                s.enters > 0 && s.built > 0,
                "{tiers} hot {hot}: traces ran {s:?}"
            );
        }
    }
}

#[test]
fn switching_the_arm_tier_around_the_code_write_changes_nothing() {
    let mut base = arm_engine(0);
    let want = drive(&mut base, 6, 1, vec![]);
    for at in 0..3u64 {
        let mut e = arm_engine(0);
        let sb = EngineTiers {
            arm: ArmTier::Superblock,
            sharc: SharcTier::Interp,
        };
        let actions: Vec<(u64, Action<'_, Arm0>)> = vec![
            (at, switch(sb)),
            (at + 2, switch(EngineTiers::BASELINE)),
            (at + 3, switch(sb)),
        ];
        assert_eq!(drive(&mut e, 6, 1, actions), want, "switch at tick {at}");
    }
}

#[test]
fn a_host_without_tiers_refuses_a_tier_and_the_fake_accepts_any() {
    struct Plain;
    impl ArmHost for Plain {
        fn tick(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn take_messages(&mut self, _: &mut Vec<Message>) {}
        fn midi(&mut self, _: &[u8]) {}
    }
    let mut p = Plain;
    assert!(p.set_tier(ArmTier::Baseline).is_ok());
    assert!(p
        .set_tier(ArmTier::Superblock)
        .unwrap_err()
        .contains("no tier sb"));
    assert_eq!((p.tier(), p.tier_stats()), (ArmTier::Baseline, None));
    let mut f = FakeArm::default();
    f.set_tier(ArmTier::Superblock).unwrap();
    assert_eq!(f.tier(), ArmTier::Superblock);
    let mut b: Box<dyn ArmHost> = Box::new(FakeArm::default());
    b.set_tier(ArmTier::Superblock).unwrap();
    assert_eq!(b.tier(), ArmTier::Superblock);
}

#[test]
fn input_events_reach_every_tier_alike() {
    // the live input path (note on through the ring) changes ARM memory identically in every tier
    let run = |tiers: EngineTiers| {
        let mut e = arm_engine(0);
        e.set_tiers(tiers).unwrap();
        let (mut host, mut eng) = link(16);
        assert!(host.events.push(LleEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 90
        }));
        e.drain(&mut eng.events);
        e.run_ticks(3).unwrap();
        e.handle_event(LleEvent::NoteOff {
            channel: 0,
            note: 60,
            velocity: 0,
        });
        e.run_ticks(3).unwrap();
        (e.digest(), e.stats.events_midi)
    };
    let want = run(EngineTiers::BASELINE);
    for t in EngineTiers::all_available() {
        assert_eq!(run(t), want, "{t}");
    }
}

// ---- real firmware, when present -----------------------------------------------------------

/// First ticks of the real boot, every tier combination against the baseline. Needs the images
/// of `load/mod.rs` in the directory named by `NS4_LLE_DIR` (`NS4_LLE_TICKS`, default 400); without
/// them the test says so and passes (D20, D128: the images are local only).
#[test]
fn the_real_boot_is_identical_across_tiers_when_the_images_are_present() {
    use crate::load::{read_dir, SLOTS};
    use crate::tier_chips::build_tiered_chips;
    let Some(dir) = std::env::var_os("NS4_LLE_DIR") else {
        eprintln!("skipped: NS4_LLE_DIR is not set (no firmware images)");
        return;
    };
    let images = match read_dir(std::path::Path::new(&dir)) {
        Ok(i) if i.arm.is_some() && !i.chips.is_empty() => i,
        _ => {
            eprintln!("skipped: {dir:?} has no ARM images and DSP images");
            return;
        }
    };
    let ticks: u64 = std::env::var("NS4_LLE_TICKS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(400);
    let run = |tiers: EngineTiers| {
        let im = images.arm.as_ref().unwrap();
        let arm = Arm0::boot(&im.code, &im.sram, im.eeprom.as_deref()).unwrap();
        let chips = build_tiered_chips(&images, SharcTier::Interp).unwrap();
        let routes = crate::load::default_routes(&chips.chips);
        let mut e = LleEngine::new_tiered(arm, chips, routes, Precision::Exact, tiers).unwrap();
        let t = drive(&mut e, ticks, (ticks / 4).max(1), vec![]);
        (t, e.tier_report())
    };
    let (want, _) = run(EngineTiers::BASELINE);
    for tiers in EngineTiers::all_available().into_iter().skip(1) {
        let (got, report) = run(tiers);
        assert_eq!(got, want, "{tiers} ({} slots)", SLOTS.len());
        eprintln!(
            "{tiers}: arm tick p50 {} ns, nodes {:?}",
            report.arm_tick.p50,
            report.nodes.len()
        );
    }
}

#[test]
fn the_arm_tier_counters_survive_a_tier_switch() {
    let mut e = arm_engine(0);
    let sb = EngineTiers {
        arm: ArmTier::Superblock,
        sharc: SharcTier::Interp,
    };
    e.set_tiers(sb).unwrap();
    e.arm.sb.cfg.hot = 0;
    e.run_ticks(2).unwrap();
    let before = e.arm.tier_stats().unwrap();
    assert!(before.built > 0 && before.enters > 0, "{before:?}");
    e.set_tiers(EngineTiers::BASELINE).unwrap();
    let after = e.arm.tier_stats().unwrap();
    assert_eq!(after.tier, ArmTier::Baseline);
    assert_eq!((after.built, after.enters), (before.built, before.enters));
    e.set_tiers(sb).unwrap();
    e.arm.sb.cfg.hot = 0;
    e.run_ticks(2).unwrap();
    assert!(e.arm.tier_stats().unwrap().enters >= before.enters);
}
