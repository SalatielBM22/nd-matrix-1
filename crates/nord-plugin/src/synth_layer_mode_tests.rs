//! Synth B and C have their own oscillator mode parameter (`synth_{b,c}_osc_mode`): `0` follows
//! `synth_osc_mode`, `1..=4` are Analog, Wavetable, FM and Samples.

use crate::params::Stage4Params;
use crate::program_hold::Group;
use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::{IntParam, IntRange};
use nord_core::engine::Stage4Engine;
use nord_core::synth::SynthOscMode::{self, Analog, Fm, Sample, Wavetable};
use std::sync::Arc;

fn params(shared: i32, b: i32, c: i32) -> Arc<Stage4Params> {
    let int = |v, max| IntParam::new("t", v, IntRange::Linear { min: 0, max });
    let p = Arc::new(Stage4Params {
        synth_osc_mode: int(shared, 3),
        synth_b_osc_mode: int(b, 4),
        synth_c_osc_mode: int(c, 4),
        ..Stage4Params::default()
    });
    p.program_hold.bind(&p);
    p
}

fn modes(e: &Stage4Engine) -> [SynthOscMode; 3] {
    [e.synth_a.osc_mode, e.synth_b.osc_mode, e.synth_c.osc_mode]
}

/// An engine as a program load leaves it, with the host groups held.
fn loaded(p: &Stage4Params) -> Stage4Engine {
    let mut e = Stage4Engine::new(48_000.0);
    e.synth_a.osc_mode = Fm;
    e.synth_b.osc_mode = Wavetable;
    e.synth_c.osc_mode = Analog;
    e.synth_a.cutoff_hz = 777.0;
    e.synth_b.cutoff_hz = 888.0;
    p.program_hold.hold(Group::PROGRAM);
    e
}

#[test]
fn b_and_c_follow_the_shared_mode_by_default_and_override_it_alone() {
    let d = Stage4Params::default();
    assert_eq!(
        (d.synth_b_osc_mode.value(), d.synth_c_osc_mode.value()),
        (0, 0)
    );
    let mut e = Stage4Engine::new(48_000.0);
    params(3, 0, 0).sync_to_engine(&mut e);
    assert_eq!(modes(&e), [Sample; 3]);
    params(0, 4, 3).sync_to_engine(&mut e);
    assert_eq!(modes(&e), [Analog, Sample, Fm]);
}

#[test]
fn moving_the_shared_mode_after_a_program_load_behaves_as_before() {
    let p = params(2, 0, 0);
    let mut e = loaded(&p);
    p.sync_to_engine(&mut e);
    assert_eq!(modes(&e), [Fm, Wavetable, Analog], "the program's modes");
    p.program_hold.set_test_value("synth_osc_mode", 0.123);
    p.sync_to_engine(&mut e);
    assert_eq!(modes(&e), [Fm; 3], "host value 2 reaches all three");
}

#[test]
fn a_layer_mode_edit_releases_no_other_synth_setting() {
    let p = params(0, 4, 0);
    let mut e = loaded(&p);
    p.program_hold.arm(Group::SynthModeB.bit());
    p.sync_to_engine(&mut e);
    assert_eq!(modes(&e), [Fm, Sample, Analog]);
    assert_eq!((e.synth_a.cutoff_hz, e.synth_b.cutoff_hz), (777.0, 888.0));
    assert!(p.program_hold.owned_by_program(Group::Synth));
    assert!(p.program_hold.owned_by_program(Group::SynthModeC));
}

#[test]
fn a_held_layer_override_keeps_the_programs_mode_when_the_synth_group_arms() {
    let p = params(0, 4, 0);
    let mut e = loaded(&p);
    p.program_hold.arm(Group::Synth.bit());
    p.sync_to_engine(&mut e);
    assert_eq!(modes(&e), [Analog, Wavetable, Analog]);
}

#[test]
fn a_saved_layer_mode_wins_again_after_reopen() {
    let p = params(0, 4, 0);
    p.program_hold.hold(Group::PROGRAM);
    p.program_hold.arm(Group::SynthModeB.bit());
    let json = serde_json::to_string(&p.library_state.map(Clone::clone)).unwrap();

    let q = params(0, 4, 0);
    q.library_state.set(serde_json::from_str(&json).unwrap());
    let mut e = loaded(&q);
    q.program_hold.arm(q.library_state.take_rearm().0);
    q.sync_to_engine(&mut e);
    assert_eq!(modes(&e), [Fm, Sample, Analog]);
}
