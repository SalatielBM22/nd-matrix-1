//! Exactness of the tiers through the whole engine: for every tier combination the digest (host
//! buffers, ARM state hash, routing counters, every DSP core's registers, step counter and data
//! window) and the host buffer are bit-identical to the baseline, at checkpoints along the run,
//! across mid-run switches, across code written into a DSP code page and across an ARM write into
//! its own code page. Synthetic images only; the real-firmware test skips cleanly without them.

use crate::arm::{ArmHost, FakeArm};
use crate::engine::{LleEngine, Precision};
use crate::node::TierNode;
use crate::telemetry::LleTierTelemetry;
use crate::tier_chips::TieredChips;
use crate::tier_fixtures::{fx_node, tone_node, CODE, IN_BASE};
use crate::tiers::{ArmTier, EngineTiers, SharcTier};
use nord_arm::machine::system::Message;
use nord_sharc::runner::audio_bus::{BusNode, Dest, Route};

/// A DSP-only world: ARM messages from a script into two tone chips and an FX-like chip.
fn script(ticks: u64) -> Vec<(u64, Message)> {
    let mut rng = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut out = Vec::new();
    for t in (0..ticks).step_by(7) {
        for k in 0..4u32 {
            let r = next();
            // one word in five is exactly zero, so the flags (AZ) take both values
            let v = if r % 5 == 0 {
                0
            } else {
                ((r >> 40) as f32 / (1u64 << 23) as f32 - 1.0).to_bits()
            };
            // PNO core 1 (comm 1) and ORG core 2 (comm 2): DM word IN_BASE + k
            for (comm, base) in [(1u8, 0x2800_0000u32), (2, 0x2880_0000)] {
                out.push((
                    t,
                    Message {
                        path: 2,
                        comm,
                        word1: base + 4 * (IN_BASE + k),
                        word2: if v == 0 {
                            0
                        } else {
                            v ^ (u32::from(comm) * 0x1000)
                        },
                        pc: 0,
                    },
                ));
            }
        }
    }
    out
}

pub(crate) fn dsp_chips() -> TieredChips {
    let mut chips = Vec::new();
    let mut handles = Vec::new();
    for (comm, core, name, node) in [
        (1, 1, "pno1", tone_node("pno1")),
        (2, 2, "org2", tone_node("org2")),
        (0, 1, "fx1", fx_node("fx1")),
    ] {
        let (n, h) = TierNode::pass(node);
        chips.push(crate::engine::ChipNode {
            comm,
            core,
            name: name.into(),
            node: Box::new(n) as Box<dyn BusNode>,
        });
        handles.push(h);
    }
    TieredChips { chips, handles }
}

pub(crate) fn routes() -> Vec<Route> {
    let r = |from, to, gain| Route { from, to, gain };
    vec![
        r(0, Dest::Node(2), 1.0),
        r(1, Dest::Node(2), 0.5),
        r(2, Dest::Host, 1.0),
    ]
}

fn dsp_engine(ticks: u64) -> LleEngine<FakeArm> {
    let arm = FakeArm {
        script: script(ticks),
        ..Default::default()
    };
    LleEngine::new_tiered(
        arm,
        dsp_chips(),
        routes(),
        Precision::Exact,
        EngineTiers::BASELINE,
    )
    .unwrap()
}

/// What a run leaves behind to compare.
#[derive(Debug, PartialEq)]
pub(crate) struct Trace {
    /// `digest()` after every `every` ticks and at the end.
    digests: Vec<u64>,
    left: Vec<u32>,
    right: Vec<u32>,
}

pub(crate) fn trace<A: ArmHost>(e: &mut LleEngine<A>, digests: Vec<u64>) -> Trace {
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect();
    Trace {
        digests,
        left: bits(&e.host().left),
        right: bits(&e.host().right),
    }
}

/// Runs `ticks` ticks, applying `(tick, action)` before the tick it names and checkpointing
/// every `every` ticks.
pub(crate) type Action<'a, A> = Box<dyn FnMut(&mut LleEngine<A>) + 'a>;

pub(crate) fn drive<A: ArmHost>(
    e: &mut LleEngine<A>,
    ticks: u64,
    every: u64,
    mut actions: Vec<(u64, Action<'_, A>)>,
) -> Trace {
    let mut digests = Vec::new();
    for t in 0..ticks {
        for (at, a) in actions.iter_mut() {
            if *at == t {
                a(e);
            }
        }
        e.step().unwrap();
        if (t + 1) % every == 0 {
            digests.push(e.digest());
        }
    }
    if !ticks.is_multiple_of(every) {
        digests.push(e.digest());
    }
    trace(e, digests)
}

pub(crate) fn switch<A: ArmHost>(t: EngineTiers) -> Action<'static, A> {
    Box::new(move |e| e.set_tiers(t).unwrap())
}

const TICKS: u64 = 260;
const EVERY: u64 = 65;

fn baseline_dsp() -> Trace {
    let mut e = dsp_engine(TICKS);
    drive(&mut e, TICKS, EVERY, vec![])
}

#[test]
fn the_baseline_is_not_trivial_so_equality_means_something() {
    let t = baseline_dsp();
    assert_eq!(t.digests.len(), (TICKS / EVERY) as usize);
    assert!(
        t.digests.windows(2).all(|w| w[0] != w[1]),
        "the state moves between checkpoints: {:x?}",
        t.digests
    );
    assert!(t.left.len() > 100, "host frames: {}", t.left.len());
    assert!(
        t.left.iter().chain(&t.right).any(|b| *b != 0),
        "the host buffer is not silence: ARM message to DM to load/compute/store to the host"
    );
}

#[test]
fn every_tier_combination_equals_the_baseline_at_every_checkpoint_and_in_the_host_buffer() {
    let want = baseline_dsp();
    for tiers in EngineTiers::all_available() {
        let mut e = dsp_engine(TICKS);
        e.set_tiers(tiers).unwrap();
        let got = drive(&mut e, TICKS, EVERY, vec![]);
        assert_eq!(got, want, "{tiers}");
        let r = e.tier_report();
        assert_eq!(r.tiers, tiers);
        if tiers.sharc != SharcTier::Interp {
            assert_eq!(r.nodes_on(tiers.sharc), 3, "{tiers}: every node armed");
            assert!(
                r.uop_step_share() > 0.5,
                "{tiers}: the engine really ran {r:?}"
            );
        } else {
            assert_eq!(r.uop_step_share(), 0.0, "{tiers}");
        }
    }
}

#[test]
fn switching_tiers_mid_run_in_every_order_changes_nothing() {
    let want = baseline_dsp();
    let all = EngineTiers::all_available();
    // walk through every tier in turn, then back to the baseline, then jump to the last
    let mut e = dsp_engine(TICKS);
    let n = all.len() as u64;
    let mut actions: Vec<(u64, Action<'_, FakeArm>)> = Vec::new();
    for (i, t) in all.iter().enumerate() {
        actions.push((13 + i as u64 * (TICKS - 20) / n, switch(*t)));
    }
    actions.push((TICKS - 9, switch(EngineTiers::BASELINE)));
    actions.push((TICKS - 4, switch(*all.last().unwrap())));
    let got = drive(&mut e, TICKS, EVERY, actions);
    assert_eq!(got, want);
    // a second order: the reverse
    let mut e = dsp_engine(TICKS);
    let actions = all
        .iter()
        .rev()
        .enumerate()
        .map(|(i, t)| (11 + i as u64 * (TICKS - 20) / n, switch(*t)))
        .collect();
    assert_eq!(drive(&mut e, TICKS, EVERY, actions), want);
}

/// Replaces the `[0x0180, 0x1ecc]` instruction at `CODE + 5` of `node` (parcels written through
/// the short-word window, the way a program load does) by two NOPs, or puts it back.
fn patch(node: usize, code: [u16; 2]) -> Action<'static, FakeArm> {
    Box::new(move |e| {
        let c = e.bus.nodes_mut()[node].core_mut().unwrap();
        for (k, p) in code.iter().enumerate() {
            c.dm_write(CODE + 5 + k as u32, u32::from(*p)).unwrap();
        }
    })
}

#[test]
fn code_written_into_a_dsp_code_page_between_ticks_is_seen_by_every_tier() {
    const ORIG: [u16; 2] = [0x0180, 0x1ecc];
    const NOPS: [u16; 2] = [0x0001, 0x0001];
    let plan = || -> Vec<(u64, Action<'static, FakeArm>)> {
        vec![
            (70, patch(0, NOPS)),  // different code: dropped and retranslated
            (110, patch(0, NOPS)), // the same bytes again: kept by the hash compare
            (150, patch(0, ORIG)), // back
            (151, patch(2, NOPS)), // another node, the next tick
        ]
    };
    let mut e = dsp_engine(TICKS);
    let want = drive(&mut e, TICKS, EVERY, plan());
    assert_ne!(
        want,
        baseline_dsp(),
        "the patch changes the run, or it tests nothing"
    );
    for tiers in EngineTiers::all_available() {
        let mut e = dsp_engine(TICKS);
        e.set_tiers(tiers).unwrap();
        assert_eq!(drive(&mut e, TICKS, EVERY, plan()), want, "{tiers}");
        if tiers.sharc != SharcTier::Interp {
            let n = &e.tier_report().nodes[0];
            assert!(
                n.uop.translations >= 1 && n.uop.maintain_calls >= 1,
                "{tiers}: the code write reached the engine: {n:?}"
            );
        }
    }
}

#[test]
fn an_unarmed_node_after_a_switch_back_runs_on_the_interpreter() {
    let mut e = dsp_engine(TICKS);
    e.set_tiers(EngineTiers {
        arm: ArmTier::Baseline,
        sharc: SharcTier::Uop,
    })
    .unwrap();
    e.run_ticks(60).unwrap();
    let armed = e.tier_report();
    assert!(armed.nodes.iter().all(|n| n.uop.steps_uop > 0));
    e.set_tiers(EngineTiers::BASELINE).unwrap();
    e.run_ticks(60).unwrap();
    let after = e.tier_report();
    for (a, b) in armed.nodes.iter().zip(&after.nodes) {
        assert_eq!(b.effective, SharcTier::Interp, "{}", b.name);
        assert_eq!(
            b.uop.steps_uop, a.uop.steps_uop,
            "no uop steps once disarmed"
        );
        assert!(b.pass.n > a.pass.n);
    }
}

#[test]
fn the_default_path_is_byte_identical_to_chips_without_the_tier_wrapper() {
    // `new` with plain `CoreNode`s: what the engine did before the tiers existed
    let plain = |name: &str, comm, core, node: nord_sharc::runner::audio_bus_node::CoreNode| {
        crate::engine::ChipNode {
            comm,
            core,
            name: name.into(),
            node: Box::new(node) as Box<dyn BusNode>,
        }
    };
    let chips = vec![
        plain("pno1", 1, 1, tone_node("pno1")),
        plain("org2", 2, 2, tone_node("org2")),
        plain("fx1", 0, 1, fx_node("fx1")),
    ];
    let arm = FakeArm {
        script: script(TICKS),
        ..Default::default()
    };
    let mut e = LleEngine::new(arm, chips, routes(), Precision::Exact).unwrap();
    assert_eq!(e.tiers(), EngineTiers::default());
    let t = drive(&mut e, TICKS, EVERY, vec![]);
    assert_eq!(
        t.digests, GOLDEN,
        "the engine's digest of the FakeArm DSP world changed"
    );
    assert_eq!(t, baseline_dsp());
}

/// The digests of the FakeArm DSP world (`script`, `dsp_engine` over plain `CoreNode`s, `TICKS`
/// ticks, a checkpoint every `EVERY`).
///
/// EMPIRICAL: recorded from the plain `CoreNode` path (no `TierNode`) at the commit that added
/// the tiers' follow-up, identical in the debug and the release build. A regression pin for the
/// default path (engine, clock, router, bus, core digest), not evidence of agreement with
/// hardware. A change to the fixture, the script or the digest definition changes it on purpose:
/// re-record it then and say why in the commit.
const GOLDEN: [u64; 4] = [
    0x7059_6269_57a0_3e64,
    0xc816_cff6_40d2_d074,
    0xe56b_478c_a1df_e157,
    0x3781_4866_3e53_3bd7,
];

// ---- whole-core lockstep: what the digest does not hash ---------------------------------------

use nord_sharc::core::Core;

/// `edit(tick, engine)` runs on both engines before each tick; `plan` switches the fast engine.
type Edit<'a> = &'a dyn Fn(u64, &mut LleEngine<FakeArm>);

/// A baseline and a tiered engine side by side: after every tick every DSP core of the tiered
/// engine must equal the baseline's by `Core::state_mismatch` (flags, MR, STKY, float extensions,
/// interrupt latches, ... on top of what `digest()` hashes).
fn lockstep(plan: &[(u64, EngineTiers)], ticks: u64, edit: Edit<'_>) -> Result<(), String> {
    let (mut base, mut fast) = (dsp_engine(ticks), dsp_engine(ticks));
    for t in 0..ticks {
        for (at, tiers) in plan {
            if *at == t {
                fast.set_tiers(*tiers)
                    .map_err(|e| format!("tick {t}: {e}"))?;
            }
        }
        edit(t, &mut base);
        edit(t, &mut fast);
        base.step()?;
        fast.step()?;
        for n in 0..3 {
            let a: &Core = base.bus.nodes_mut()[n].core_mut().unwrap();
            let b: &Core = fast.bus.nodes_mut()[n].core_mut().unwrap();
            if let Some(m) = a.state_mismatch(b) {
                return Err(format!("tick {t} node {n}: {m}"));
            }
        }
    }
    Ok(())
}

fn no_edit(_: u64, _: &mut LleEngine<FakeArm>) {}

#[test]
fn the_program_exercises_flags_and_mr() {
    // the lockstep below only means something if flags, MR and both paths of the conditional
    // jump really vary in the baseline
    let mut e = dsp_engine(TICKS);
    let (mut flags, mut mr, mut steps) = (
        std::collections::BTreeSet::new(),
        false,
        std::collections::BTreeSet::new(),
    );
    let mut last = 0;
    for _ in 0..TICKS {
        e.step().unwrap();
        let c: &Core = e.bus.nodes_mut()[0].core_mut().unwrap();
        flags.insert((c.flags.az, c.flags.an));
        mr |= c.mr != [0, 0];
        if c.steps != last {
            steps.insert(c.steps - last);
            last = c.steps;
        }
    }
    assert!(mr, "the multiplier wrote MR");
    assert!(flags.len() >= 2, "AZ/AN took several values: {flags:?}");
    assert!(
        steps.len() >= 2,
        "the conditional jump went both ways (steps per pass): {steps:?}"
    );
}

#[test]
fn every_tier_combination_stays_in_lockstep_with_the_baseline_core_by_core() {
    for tiers in EngineTiers::all_available() {
        lockstep(&[(0, tiers)], TICKS, &no_edit).unwrap_or_else(|e| panic!("{tiers}: {e}"));
    }
}

#[test]
fn a_switching_walk_and_dsp_code_writes_stay_in_lockstep() {
    let all = EngineTiers::all_available();
    let plan: Vec<(u64, EngineTiers)> = all
        .iter()
        .enumerate()
        .map(|(i, t)| (9 + 23 * i as u64, *t))
        .chain([
            (TICKS - 30, EngineTiers::BASELINE),
            (TICKS - 20, *all.last().unwrap()),
        ])
        .collect();
    let edit = |t: u64, e: &mut LleEngine<FakeArm>| match t {
        70 | 110 => patch(0, [0x0001, 0x0001])(e),
        150 => patch(0, [0x0180, 0x1ecc])(e),
        _ => {}
    };
    lockstep(&plan, TICKS, &edit).unwrap();
}

#[test]
fn the_digest_does_not_hash_flags_but_the_lockstep_comparison_does() {
    let (mut a, mut b) = (dsp_engine(8), dsp_engine(8));
    a.run_ticks(8).unwrap();
    b.run_ticks(8).unwrap();
    assert_eq!(a.digest(), b.digest());
    let c = b.bus.nodes_mut()[0].core_mut().unwrap();
    c.flags.az = !c.flags.az;
    assert_eq!(
        a.digest(),
        b.digest(),
        "a wrong AZ is invisible to the digest"
    );
    let x: &Core = a.bus.nodes_mut()[0].core_mut().unwrap();
    let y: &Core = b.bus.nodes_mut()[0].core_mut().unwrap();
    assert!(x.state_mismatch(y).unwrap().starts_with("flags"));
    let c = b.bus.nodes_mut()[0].core_mut().unwrap();
    c.flags.az = !c.flags.az;
    c.mr[0] += 1;
    let (x, y): (&Core, &Core) = (
        a.bus.nodes_mut()[0].core_mut().unwrap(),
        b.bus.nodes_mut()[0].core_mut().unwrap(),
    );
    assert!(
        x.state_mismatch(y).unwrap().starts_with("mr"),
        "and so is MR"
    );
}
