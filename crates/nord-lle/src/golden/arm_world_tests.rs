//! A firmware-free world with a real `Arm0`: the timer handler of `tier_cross_tests` (a synthetic
//! ARM program that sends one DSP message per tick through the ORG port) drives the synthetic
//! chips of `SynthWorld`. Unlike the scripted `EchoArm`, `Arm0` has ARM tiers, so the golden
//! matrix reports real superblock entries here, which is what the `unexercised` guard needs to
//! see once (`sb_enters` is `Some` and above 0).
//!
//! Scope, measured: this does NOT detect an ARM-tier arithmetic fault. With `wrapping_add(1)`
//! added to `add_reg` or `add_imm` in `nord-arm/.../exec_alu/special.rs`, every `nord-lle` test
//! stays green, this world and `tier_cross_tests` included, because the timer handler is taken
//! by the interpreter, not by a superblock. ARM-tier equality is evidence only on the real
//! firmware (`NS4_LLE_DIR`, `fw_tests.rs`, `tier_arm_tests`); `nord-arm`'s own suites kill that
//! mutation.

use super::matrix::{run_matrix, RowResult};
use super::run::run_engine;
use super::scenario::{find, Scenario};
use super::synth::SynthWorld;
use super::world::{Built, World};
use crate::arm::Arm0;
use crate::tier_cross_tests::machine;
use crate::tiers::{ArmTier, EngineTiers};
use nord_sharc::runner::audio_bus::BusNode;

/// `SynthWorld`'s chips and routes behind a real ARM0 running the synthetic program.
struct ArmWorld;

impl World for ArmWorld {
    fn label(&self) -> String {
        "synthetic chips, real ARM0".into()
    }

    fn fingerprint(&self, sc: &Scenario) -> u64 {
        SynthWorld.fingerprint(sc)
    }

    fn build(&self, sc: &Scenario) -> Result<Built, String> {
        let mut arm = Arm0::from_booted(machine(), 0);
        arm.tick_insns = 4_000;
        // build traces from the first dispatch, so a short run enters superblocks
        arm.sb.cfg.hot = 1;
        Ok(Built {
            arm: Box::new(arm),
            ..SynthWorld.build(sc)?
        })
    }

    fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
        SynthWorld.send_nodes(sc)
    }
}

#[test]
fn the_real_arm_sends_messages_and_the_chips_sound() {
    let sc = find("fx-chain").unwrap();
    let o = run_engine(&ArmWorld, sc, 120, EngineTiers::BASELINE).unwrap();
    assert!(
        o.posts.iter().any(|p| !p.is_empty()),
        "ARM messages arrived"
    );
    assert!(
        !o.pin.streams["host"].silent(),
        "{:?}",
        o.pin.streams["host"]
    );
}

#[test]
fn every_arm_tier_enters_superblocks_and_equals_the_baseline_here() {
    let sc = find("fx-chain").unwrap();
    let rep = run_matrix(&ArmWorld, sc, 120, 2);
    assert!(rep.ok(), "{}", rep.render());
    let sb = EngineTiers {
        arm: ArmTier::Superblock,
        ..EngineTiers::BASELINE
    };
    let o = run_engine(&ArmWorld, sc, 120, sb).unwrap();
    assert!(o.sb_enters.unwrap_or(0) > 0, "{:?}", o.sb_enters);
    let row = rep
        .rows
        .iter()
        .find(|r| r.label == format!("engine {sb}"))
        .unwrap();
    assert_eq!(row.result, RowResult::Equal);
    assert!(!row.note.contains("no tiers"), "{}", row.note);
}
