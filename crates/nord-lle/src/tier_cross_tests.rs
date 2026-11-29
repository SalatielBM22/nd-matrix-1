//! The two tier matrices crossed: a real `Arm0` runs a synthetic program whose timer interrupt
//! handler sends DSP messages through the ORG port every tick, the messages reach tiered DSP
//! nodes, and digest and host buffer must equal the baseline for every combination (including
//! the ARM tier on and the SHARC tier on at once, and switches in both at the same tick).
//! Synthetic images only; the real firmware crosses them in `tier_arm_tests`.

use crate::arm::{Arm0, ArmHost};
use crate::engine::{LleEngine, Precision};
use crate::tier_arm_tests::{self_modifying_program, ARM_CODE};
use crate::tier_chips::TieredChips;
use crate::tier_fixtures::IN_BASE;
use crate::tier_tests::{drive, dsp_chips, routes, switch, Action, Trace};
use crate::tiers::{ArmTier, EngineTiers, SharcTier};
use nord_arm::machine::boot::TIMER_IRQ;
use nord_arm::machine::sysbus::{PORT1_BASE, PORT2_BASE};
use nord_arm::machine::Machine;

const TICKS: u64 = 120;
const EVERY: u64 = 30;
/// Where the handler counts its calls (a page that is not code).
const COUNTER: u32 = ARM_CODE + 0x1000;
/// The ORG (comm 2) port the handler writes: comm `n` is at `PORT2_BASE + 0x10 * n`.
const ORG_PORT: u32 = PORT2_BASE + 0x20;
/// Message word 1: path 2, core 2, DM word `IN_BASE` (`route.rs`: `0x28800000 + 4w`).
const ORG_ADDR: u32 = 0x2880_0000 + 4 * IN_BASE;

/// The self-modifying program with a timer handler that counts and sends `ORG_ADDR, 0, 0.5 | n`
/// (a float near 0.5 whose low bits are the call count `n`).
fn program() -> Vec<u32> {
    let mut w = self_modifying_program();
    w.truncate(0x12);
    w.extend([
        0xE59F_502C, // ldr r5,[pc,#0x2C]  ; &counter
        0xE595_6000, // ldr r6,[r5]
        0xE286_6001, // add r6,r6,#1
        0xE585_6000, // str r6,[r5]
        0xE59F_7020, // ldr r7,[pc,#0x20]  ; the ORG port
        0xE59F_8020, // ldr r8,[pc,#0x20]  ; message word 1
        0xE587_8000, // str r8,[r7]
        0xE3A0_9000, // mov r9,#0          ; the pad word
        0xE587_9000, // str r9,[r7]
        0xE59F_A014, // ldr r10,[pc,#0x14] ; 0.5f
        0xE18A_A006, // orr r10,r10,r6
        0xE587_A000, // str r10,[r7]
        0xE12F_FF1E, // bx lr
        COUNTER,
        ORG_PORT,
        ORG_ADDR,
        0x3F00_0000,
    ]);
    w
}

/// The machine the tests above run; the golden harness reuses it as a firmware-free real ARM0.
pub(crate) fn machine() -> Machine {
    let mut m = Machine::new();
    for (i, w) in program().iter().enumerate() {
        m.bus.mem.write32(ARM_CODE + 4 * i as u32, *w);
    }
    m.cpu.r[15] = ARM_CODE;
    m.bus.mem.map(PORT2_BASE, 0x2000);
    m.bus.mem.map(PORT1_BASE, 0x1000);
    let slot = m.layout.irq_table + 4 * TIMER_IRQ;
    m.bus.mem.write32(slot, ARM_CODE + 0x48);
    m
}

fn engine(tiers: EngineTiers) -> LleEngine<Arm0> {
    let mut arm = Arm0::from_booted(machine(), 0);
    arm.tick_insns = 4_000;
    let chips: TieredChips = dsp_chips();
    let mut e = LleEngine::new_tiered(arm, chips, routes(), Precision::Exact, tiers).unwrap();
    // build traces from the first dispatch, so the ARM tier is exercised in a short run
    e.arm.sb.cfg.hot = 1;
    e
}

fn baseline() -> Trace {
    drive(&mut engine(EngineTiers::BASELINE), TICKS, EVERY, vec![])
}

#[test]
fn the_arm_program_really_sends_messages_into_the_dsp_nodes() {
    let mut e = engine(EngineTiers::BASELINE);
    e.run_ticks(TICKS).unwrap();
    assert_eq!(
        e.stats.messages, TICKS,
        "one message per tick, from the ARM program"
    );
    assert_eq!(
        e.router.sent.values().sum::<u64>(),
        TICKS,
        "all routed: {:?}",
        e.router.sent
    );
    assert_eq!(e.arm.machine.bus.mem.read32(COUNTER), TICKS as u32);
    let host = e.host();
    assert!(
        host.left.iter().chain(&host.right).any(|x| *x != 0.0),
        "the ARM's words reached the host through load, compute and store"
    );
}

#[test]
fn real_arm_messages_into_tiered_dsp_nodes_equal_the_baseline_in_every_combination() {
    let want = baseline();
    for tiers in EngineTiers::all_available() {
        let mut e = engine(tiers);
        e.arm.sb.cfg.hot = 1;
        assert_eq!(drive(&mut e, TICKS, EVERY, vec![]), want, "{tiers}");
        if tiers.arm != ArmTier::Baseline {
            let s = e.arm.tier_stats().unwrap();
            assert!(s.enters > 0, "{tiers}: the ARM traces ran: {s:?}");
        }
    }
}

#[test]
fn switching_both_sides_at_the_same_tick_changes_nothing() {
    let want = baseline();
    let all = EngineTiers::all_available();
    let mut e = engine(EngineTiers::BASELINE);
    let mut actions: Vec<(u64, Action<'_, Arm0>)> = Vec::new();
    for (i, t) in all.iter().enumerate() {
        actions.push((7 + 11 * i as u64, switch(*t)));
    }
    actions.push((TICKS - 12, switch(EngineTiers::BASELINE)));
    actions.push((
        TICKS - 5,
        switch(EngineTiers {
            arm: ArmTier::Superblock,
            sharc: SharcTier::Uop,
        }),
    ));
    assert_eq!(drive(&mut e, TICKS, EVERY, actions), want);
}
