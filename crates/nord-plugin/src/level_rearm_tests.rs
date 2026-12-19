//! A level knob (or the master level) moved after a program load changes only itself (D328, OQ57).
//!
//! A:11 NS4 Palette stores organ A 0.299, piano A 0.992, piano B 0.425. Before D328 one moved
//! level rewrote all seven from the host defaults (organ 0.64, piano A 0.68, piano B 0), which put
//! the organ 20.6 dB closer to the piano (`docs/research/a11-organ-balance.md`).

use crate::loader::{LoadJob, Loaded};
use crate::params::Stage4Params;
use nih_plug::prelude::{FloatParam, FloatRange};
use nord_core::cbin::ProgramDecoded;
use nord_core::engine::Stage4Engine;
use nord_gui::audio::garbage::Bin;
use std::sync::Arc;

const A11: [f32; 4] = [0.299, 0.0, 0.992, 0.425];

/// Moves a host parameter to `plain` as a host project load does: `set_plain_value` is
/// crate-private in nih-plug, so the param object is replaced in place (same address, so the
/// hold table's pointer stays valid) by one whose current value is `plain`.
fn host_set(p: &mut Arc<Stage4Params>, id: &str, plain: f32) {
    let q = Arc::get_mut(p).expect("no other holder of the params in this test");
    let new = || FloatParam::new("l", plain, FloatRange::Linear { min: 0.0, max: 1.0 });
    match id {
        "master_level" => q.master_level = new(),
        "organ_a_level" => q.organ_a_level = new(),
        "piano_a_level" => q.piano_a_level = new(),
        "piano_b_level" => q.piano_b_level = new(),
        "synth_b_level" => q.synth_b_level = new(),
        _ => panic!("{id}"),
    }
}

fn a11_loaded() -> (Arc<Stage4Params>, Stage4Engine) {
    let p = Arc::new(Stage4Params::default());
    p.program_hold.bind(&p);
    let mut prog = ProgramDecoded::default();
    prog.organ.layer_a_level = A11[0];
    prog.organ.layer_b_level = A11[1];
    prog.piano.layer_a.level = A11[2];
    prog.piano.layer_b.level = A11[3];
    let mut e = Stage4Engine::new(48_000.0);
    Loaded::default().apply(LoadJob::Program(Box::new(prog)), &mut e, &p, &Bin::inline());
    p.sync_to_engine(&mut e);
    (p, e)
}

fn bases(e: &Stage4Engine) -> [f32; 7] {
    std::array::from_fn(|i| e.layer_levels[i].base)
}

/// Organ A minus piano A in dB with the squared organ law (the piano level is linear), the
/// quantity the research note reports: stored -> the same dB as the program.
fn organ_minus_piano_db(e: &Stage4Engine) -> f32 {
    let b = bases(e);
    20.0 * (b[0] * b[0] / b[2]).log10()
}

#[test]
fn a_loaded_program_keeps_its_levels_through_the_sync() {
    let (_, e) = a11_loaded();
    assert_eq!(&bases(&e)[..4], &A11);
}

#[test]
fn moving_one_level_changes_only_that_level() {
    let (mut p, mut e) = a11_loaded();
    let before = organ_minus_piano_db(&e);
    host_set(&mut p, "synth_b_level", 0.33);
    p.sync_to_engine(&mut e);
    let b = bases(&e);
    assert_eq!(&b[..4], &A11, "organ and pianos stay the program's");
    assert!(
        (b[5] - 0.33 * 0.8).abs() < 1e-5,
        "the moved level is written"
    );
    assert!((organ_minus_piano_db(&e) - before).abs() < 1e-4);
    // The research note's numbers are the stored ones: -11.6 dB (vel 20) and -26.1 dB (vel 100)
    // come from these bases, so they cannot move while the bases do not.
    assert!(
        (before - 20.0 * (0.299f32 * 0.299 / 0.992).log10()).abs() < 1e-4,
        "stored balance"
    );
}

#[test]
fn moving_the_organ_level_leaves_the_pianos_alone() {
    let (mut p, mut e) = a11_loaded();
    host_set(&mut p, "organ_a_level", 0.5);
    p.sync_to_engine(&mut e);
    let b = bases(&e);
    assert!((b[0] - 0.5 * 0.8).abs() < 1e-5);
    assert_eq!((b[2], b[3]), (A11[2], A11[3]));
}

#[test]
fn moving_the_master_level_scales_the_stored_levels_by_its_change() {
    let (mut p, mut e) = a11_loaded();
    host_set(&mut p, "master_level", 0.4);
    p.sync_to_engine(&mut e);
    let ratio = 0.4 / 0.8;
    for (i, stored) in A11.iter().enumerate() {
        assert!((bases(&e)[i] - stored * ratio).abs() < 1e-5, "layer {i}");
    }
    // Block after block does not compound the ratio.
    p.sync_to_engine(&mut e);
    assert!((bases(&e)[2] - A11[2] * ratio).abs() < 1e-5);
}

#[test]
fn a_master_move_does_not_override_a_level_moved_too() {
    let (mut p, mut e) = a11_loaded();
    host_set(&mut p, "master_level", 0.4);
    host_set(&mut p, "piano_a_level", 0.5);
    p.sync_to_engine(&mut e);
    assert!(
        (bases(&e)[2] - 0.5 * 0.4).abs() < 1e-5,
        "absolute for the moved one"
    );
    assert!(
        (bases(&e)[0] - A11[0] * 0.5).abs() < 1e-5,
        "ratio for the rest"
    );
}

#[test]
fn a_new_load_returns_to_the_stored_levels_after_a_move() {
    let (mut p, mut e) = a11_loaded();
    host_set(&mut p, "organ_a_level", 0.9);
    p.sync_to_engine(&mut e);
    let mut prog = ProgramDecoded::default();
    prog.organ.layer_a_level = 0.2;
    Loaded::default().apply(LoadJob::Program(Box::new(prog)), &mut e, &p, &Bin::inline());
    p.sync_to_engine(&mut e);
    assert!(
        (bases(&e)[0] - 0.2).abs() < 1e-6,
        "the new program's level plays"
    );
}

#[test]
fn without_a_program_every_level_still_follows_the_host() {
    let mut p = Arc::new(Stage4Params::default());
    p.program_hold.bind(&p);
    let mut e = Stage4Engine::new(48_000.0);
    host_set(&mut p, "piano_b_level", 0.5);
    p.sync_to_engine(&mut e);
    assert!((bases(&e)[3] - 0.4).abs() < 1e-5);
    assert!((bases(&e)[0] - 0.64).abs() < 1e-5, "host default 0.8 x 0.8");
}
