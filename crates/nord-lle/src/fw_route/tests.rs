//! The hook on synthetic chips: what reaches which FX word, and that the default path is left
//! alone.

use super::desc::parse;
use super::plan::tests::{fx_l2, tone_l2};
use super::sy::tests::{put_tcbs, rx_l2};
use super::*;
use crate::arm::FakeArm;
use crate::engine::{ChipNode, Precision};
use nord_sharc::runner::audio_bus::Frame;

/// A chip that is only a memory: a pass does nothing.
struct Memory {
    core: Core,
    detached: bool,
}

impl BusNode for Memory {
    fn in_frames(&self) -> usize {
        0
    }
    fn core_mut(&mut self) -> Option<&mut Core> {
        Some(&mut self.core)
    }
    fn detach_input(&mut self) -> bool {
        self.detached = true;
        true
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(vec![])
    }
}

const NAMES: [&str; 6] = ["pno1", "pno2", "org1", "org2", "fx1", "fx2"];
/// The same chips with the SY after them.
const WITH_SY: [&str; 7] = ["pno1", "pno2", "org1", "org2", "fx1", "fx2", "sy"];

fn engine() -> LleEngine<FakeArm> {
    engine_of(&NAMES)
}

fn engine_of(names: &[&str]) -> LleEngine<FakeArm> {
    let chips = names
        .iter()
        .enumerate()
        .map(|(i, n)| ChipNode {
            comm: i as u8,
            core: 0,
            name: (*n).into(),
            node: Box::new(Memory {
                core: Core::new(&[]),
                detached: false,
            }),
        })
        .collect();
    let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    LleEngine::new(
        FakeArm::default(),
        chips,
        routes(&names).unwrap(),
        Precision::Exact,
    )
    .unwrap()
}

fn plan() -> Plan {
    let strips = |d: &str| {
        parse(&if d == "ORG" {
            tone_l2(&[0, 1])
        } else {
            tone_l2(&[1])
        })
    };
    let rings = |d: &str| parse(&rx_l2(if d == "ORG" { &[0, 1] } else { &[1] }));
    Plan {
        links: plan::links(&strips, &parse(&fx_l2())).unwrap(),
        sy: sy::rx_rings(&rings).unwrap(),
        smp: smp::Slots([[0x500, 0x50A], [0x600, 0x60A]]),
        sy_pitch: false,
    }
}

fn dm(e: &mut LleEngine<FakeArm>, node: usize) -> &mut Core {
    e.bus.nodes_mut()[node].core_mut().unwrap()
}

/// Ticks until the clock has owed at least two passes.
fn run(e: &mut LleEngine<FakeArm>) {
    for _ in 0..4 {
        e.step().unwrap();
    }
}

#[test]
fn a_transmit_half_is_split_over_the_two_fx_cores_only_when_the_wiring_is_on() {
    for on in [false, true] {
        let mut e = engine();
        let levels = on.then(|| e.set_fw_routing(plan()).unwrap());
        // PNO core 2's first half is DM 0x100..0x150: word 1 goes to FX core 1, word 41 to core 2
        let _ = dm(&mut e, 1).dm_write(0x101, 0.5f32.to_bits());
        let _ = dm(&mut e, 1).dm_write(0x129, 0.25f32.to_bits());
        run(&mut e);
        // block 2 of the synthetic FX image starts at DM 0x90
        let want = |v: f32| if on { v.to_bits() } else { 0 };
        assert_eq!(dm(&mut e, 4).dm_read(0x91), Ok(want(0.5)), "on={on}");
        assert_eq!(dm(&mut e, 5).dm_read(0x91), Ok(want(0.25)), "on={on}");
        if let Some(l) = levels {
            assert_eq!((l.peak(2, 0), l.peak(2, 1)), (0.5, 0.25));
            assert_eq!(l.peak(0, 0), 0.0);
            assert!(report(&l).contains("pno2  block 2  0.500000 / 0.250000"));
        }
    }
}

#[test]
fn pno_core_1_reaches_fx_through_the_window_of_pno_core_2() {
    let mut e = engine();
    e.set_fw_routing(plan()).unwrap();
    let _ = dm(&mut e, 0).dm_write(0x0A20_0102, 7);
    run(&mut e);
    assert_eq!(dm(&mut e, 1).dm_read(0x102), Ok(7));
    assert_eq!(dm(&mut e, 4).dm_read(0x92), Ok(7));
}

#[test]
fn the_newer_half_wins() {
    let mut e = engine();
    e.set_fw_routing(plan()).unwrap();
    let _ = dm(&mut e, 2).dm_write(0x100, 1);
    run(&mut e);
    assert_eq!(dm(&mut e, 4).dm_read(0x40), Ok(1));
    let _ = dm(&mut e, 2).dm_write(0x200, 2);
    run(&mut e);
    assert_eq!(dm(&mut e, 4).dm_read(0x40), Ok(2));
}

#[test]
fn fx_core_2_output_lands_at_the_same_strip_offset_of_fx_core_1() {
    let mut e = engine();
    // strip bases of the synthetic image are 0x40 and 0x240; FX2 points 0x8C words above the
    // second one, in core 1's memory
    e.set_fw_routing(plan()).unwrap();
    let ptr = CORE1_GLOBAL + 0x240 + 0x8C;
    let _ = dm(&mut e, 5).dm_write(FX2_OUT_PTR, ptr);
    let _ = dm(&mut e, 5).dm_write(ptr + 1, 9);
    run(&mut e);
    assert_eq!(dm(&mut e, 4).dm_read(0x40 + 0x8C + 1), Ok(9));
}

#[test]
fn an_fx_core_2_pointer_outside_the_strip_writes_nothing() {
    let mut e = engine();
    e.set_fw_routing(plan()).unwrap();
    let ptr = CORE1_GLOBAL + 0x240 + 0x104;
    let _ = dm(&mut e, 5).dm_write(FX2_OUT_PTR, ptr);
    let _ = dm(&mut e, 5).dm_write(ptr, 9);
    run(&mut e);
    assert_eq!(dm(&mut e, 4).dm_read(0x40 + 0x104), Ok(0));
}

#[test]
fn a_missing_tone_chip_is_an_error() {
    let mut e = engine();
    let mut p = plan();
    p.links[0].source = "org9";
    assert!(e.set_fw_routing(p).err().unwrap().contains("org9"));
}

#[test]
fn the_wiring_refuses_core_aliases_and_a_missing_fx_core() {
    let mut e = engine();
    e.set_core_alias(&crate::core_alias::parse("pno1:pno2").unwrap())
        .unwrap();
    assert!(e.set_fw_routing(plan()).is_err());
    assert!(routes(&["pno1".into()]).is_err());
    assert!(read_plan(Path::new("/nonexistent")).is_err());
}

#[test]
fn the_sy_frame_reaches_each_synth_core_ring_as_two_alternating_slices() {
    for on in [false, true] {
        let mut e = engine_of(&WITH_SY);
        put_tcbs(dm(&mut e, 6));
        let levels = on.then(|| e.set_fw_routing(plan()).unwrap());
        let frame = 0x9_32CA;
        let _ = dm(&mut e, 6).dm_write(0x9_3590, frame);
        // voice 0 of pno2 (word 0 and its packed twin at 40), voice 1 of org1 (words 82, 122)
        for (at, v) in [(0, 0.5f32), (40, 0.25), (82, -0.75), (122, 0.125)] {
            let _ = dm(&mut e, 6).dm_write(frame + at, v.to_bits());
        }
        run(&mut e);
        let want = |v: f32| if on { v.to_bits() } else { 0 };
        for half in [0x300, 0x400] {
            assert_eq!(dm(&mut e, 1).dm_read(half), Ok(want(0.5)), "on={on}");
            assert_eq!(dm(&mut e, 1).dm_read(half + 1), Ok(want(0.25)));
            assert_eq!(dm(&mut e, 2).dm_read(half + 4), Ok(want(-0.75)));
            assert_eq!(dm(&mut e, 2).dm_read(half + 5), Ok(want(0.125)));
            assert_eq!(dm(&mut e, 3).dm_read(half), Ok(0));
        }
        if let Some(l) = levels {
            assert!(
                report(&l).contains("sy -> org1 voices   0.750000"),
                "{}",
                report(&l)
            );
        }
    }
}

#[test]
fn an_sy_chip_with_other_transmit_descriptors_is_refused() {
    let mut e = engine_of(&WITH_SY);
    assert!(e.set_fw_routing(plan()).err().unwrap().contains("SY image"));
}

#[test]
fn only_fx_core_1_keeps_a_bus_route() {
    let names: Vec<String> = ["pno1", "smp", "fx1", "fx2"].map(String::from).into();
    let r = routes(&names).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].from, r[0].to), (2, Dest::Host));
}

/// An SMP chip that only has a transmit port: four units per pass, word `w` of unit `u` holding
/// `1 + u + w / 100`.
struct Units(Vec<Frame>);

impl BusNode for Units {
    fn in_frames(&self) -> usize {
        0
    }
    fn set_unit_port(&mut self, on: bool) -> bool {
        self.0 = (0..4 * 10)
            .map(|p| {
                let w = |w: usize| 1.0 + (p / 10) as f32 + w as f32 / 100.0;
                [w(2 * (p % 10)), w(2 * (p % 10) + 1)]
            })
            .filter(|_| on)
            .collect();
        true
    }
    fn port_output(&self, _: u32) -> &[Frame] {
        &self.0
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(vec![])
    }
}

#[test]
fn an_smp_unit_is_split_over_the_fx_cores_and_two_units_fill_a_ring_half() {
    let names: Vec<String> = ["pno1", "pno2", "org1", "org2", "fx1", "fx2", "smp"]
        .map(String::from)
        .into();
    let chips = names
        .iter()
        .zip(0..)
        .map(|(n, i)| ChipNode {
            comm: i,
            core: 0,
            name: n.clone(),
            node: if n == "smp" {
                Box::new(Units(Vec::new())) as Box<dyn BusNode>
            } else {
                Box::new(Memory {
                    core: Core::new(&[]),
                    detached: false,
                })
            },
        })
        .collect();
    let mut e = LleEngine::new(
        FakeArm::default(),
        chips,
        routes(&names).unwrap(),
        Precision::Exact,
    )
    .unwrap();
    let levels = e.set_fw_routing(plan()).unwrap();
    // the SMP node follows FX core 1 in the bus order, so its units land one pass later
    run(&mut e);
    run(&mut e);
    let mut at = |node, dm| f32::from_bits(dm_of(&mut e, node, dm));
    // FX core 1: words 0..10 of units 0 and 2; FX core 2: words 10..20 of the same units
    assert_eq!((at(4, 0x500), at(4, 0x502)), (1.0, 1.02));
    assert_eq!((at(4, 0x50A), at(4, 0x50A + 2)), (3.0, 3.02));
    assert_eq!((at(5, 0x500), at(5, 0x50A + 9)), (1.1, 3.19));
    assert!(
        report(&levels).contains("smp             3.09"),
        "{}",
        report(&levels)
    );
}

fn dm_of(e: &mut LleEngine<FakeArm>, node: usize, at: u32) -> u32 {
    dm(e, node).dm_read(at).unwrap()
}

/// A chip that records the interrupt count it was given (a `Memory` plus the SY's switch).
struct Counted(Memory, std::sync::Arc<std::sync::atomic::AtomicU32>);

impl BusNode for Counted {
    fn in_frames(&self) -> usize {
        0
    }
    fn core_mut(&mut self) -> Option<&mut Core> {
        self.0.core_mut()
    }
    fn set_isrs_per_pass(&mut self, n: u32) -> bool {
        self.1.store(n, std::sync::atomic::Ordering::Relaxed);
        true
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(vec![])
    }
}

#[test]
fn the_voice_cores_pitch_words_reach_the_sy_table_only_with_the_link() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    for on in [false, true] {
        let isrs = Arc::new(AtomicU32::new(2));
        let chips = WITH_SY
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let mut memory = Memory {
                    core: Core::new(&[]),
                    detached: false,
                };
                let node: Box<dyn BusNode> = if *n == "sy" {
                    put_tcbs(&mut memory.core);
                    sy_pitch::tests::put_rings(&mut memory.core);
                    Box::new(Counted(memory, isrs.clone()))
                } else {
                    Box::new(memory)
                };
                ChipNode {
                    comm: i as u8,
                    core: 0,
                    name: (*n).into(),
                    node,
                }
            })
            .collect();
        let names: Vec<String> = WITH_SY.map(String::from).into();
        let mut e = LleEngine::new(
            FakeArm::default(),
            chips,
            routes(&names).unwrap(),
            Precision::Exact,
        )
        .unwrap();
        e.set_fw_routing(Plan {
            sy_pitch: on,
            ..plan()
        })
        .unwrap();
        assert_eq!(isrs.load(Ordering::Relaxed), if on { 1 } else { 2 });
        // pno2 voice 1 sends from the second buffer, org1 voice 0 and org2 voice 2 from the first
        for (node, base, word, v) in [
            (1, 0xC_0050, 1, 0x62C),
            (2, 0xB_0050, 0, 0x4E6),
            (3, 0xB_0050, 2, 0xC58),
        ] {
            let _ = dm(&mut e, node).dm_write(sy_pitch::TX_BUFFER_PTR, base);
            let _ = dm(&mut e, node).dm_write(base + word, v);
        }
        run(&mut e);
        for (slot, v) in [(1, 0x62C), (16, 0x4E6), (34, 0xC58)] {
            let got = dm(&mut e, 6).dm_read(sy_pitch::TABLE + slot);
            assert_eq!(got, Ok(if on { v } else { 0 }), "on={on} slot {slot}");
        }
    }
}

#[test]
fn the_pitch_link_needs_an_sy_chip_with_its_receive_rings() {
    let wants = |e: &mut LleEngine<FakeArm>| {
        e.set_fw_routing(Plan {
            sy_pitch: true,
            ..plan()
        })
        .err()
        .unwrap()
    };
    assert!(wants(&mut engine()).contains("needs the SY chip"));
    let mut e = engine_of(&WITH_SY);
    put_tcbs(dm(&mut e, 6));
    assert!(wants(&mut e).contains("pitch ring"));
    sy_pitch::tests::put_rings(dm(&mut e, 6));
    // the test double has no interrupt count to set
    assert!(wants(&mut e).contains("interrupt count"));
}
