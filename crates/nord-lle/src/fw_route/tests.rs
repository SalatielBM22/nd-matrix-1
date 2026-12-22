//! The hook on synthetic chips: what reaches which FX word, and that the default path is left
//! alone.

use super::desc::parse;
use super::plan::tests::{fx_l2, tone_l2};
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

fn engine() -> LleEngine<FakeArm> {
    let chips = NAMES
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
    let names: Vec<String> = NAMES.iter().map(|s| s.to_string()).collect();
    LleEngine::new(
        FakeArm::default(),
        chips,
        routes(&names).unwrap(),
        Precision::Exact,
    )
    .unwrap()
}

fn plan() -> Vec<Link> {
    plan::links(
        &|d| {
            parse(&if d == "ORG" {
                tone_l2(&[0, 1])
            } else {
                tone_l2(&[1])
            })
        },
        &parse(&fx_l2()),
    )
    .unwrap()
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
    p[0].source = "org9";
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
fn only_fx_core_1_and_smp_keep_bus_routes() {
    let names: Vec<String> = ["pno1", "smp", "fx1", "fx2"].map(String::from).into();
    let r = routes(&names).unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!((r[0].from, r[0].to), (2, Dest::Host));
    assert_eq!(
        r[1].to,
        Dest::NodePort {
            node: 2,
            port: SMP_FX_PORT
        }
    );
}
