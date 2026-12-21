//! Harness logic on the synthetic world: what the committed tests prove without firmware.

use super::keys_inject::parse;
use super::matrix::{run_matrix, RowResult};
use super::run::{replay, run_engine, run_engine_keys, BusKind};
use super::scenario::{find, Scenario, SCENARIOS};
use super::synth::SynthWorld;
use super::world::{Built, World};
use crate::tiers::EngineTiers;
use nord_core::lle_io::LleEvent;
use nord_sharc::runner::audio_bus::BusNode;

const TICKS: u64 = 160;

fn runnable() -> impl Iterator<Item = &'static Scenario> {
    SCENARIOS.iter().filter(|s| s.pending.is_none())
}

#[test]
fn a_key_drives_the_synthetic_chips_and_idle_stays_silent() {
    let idle = run_engine(
        &SynthWorld,
        find("idle").unwrap(),
        TICKS,
        EngineTiers::BASELINE,
    )
    .unwrap();
    let key = run_engine(
        &SynthWorld,
        find("fx-chain").unwrap(),
        TICKS,
        EngineTiers::BASELINE,
    )
    .unwrap();
    assert!(
        idle.pin.streams.values().all(|d| d.silent()),
        "no input, no sound"
    );
    for n in ["pno1", "org2", "fx1", "host"] {
        let d = key.pin.streams[n];
        assert!(
            !d.silent() && d.finite() && d.peak > 0.0,
            "{n}: {}",
            d.text()
        );
    }
    assert_ne!(idle.pin.state, key.pin.state);
    assert!(
        key.bus_ticks > 100 && key.posts[0].len() >= 8,
        "{:?}",
        key.posts[0].len()
    );
    assert_eq!(key.names, ["pno1", "org2", "fx1"]);
}

#[test]
fn the_same_run_twice_gives_the_same_pin() {
    for sc in runnable() {
        let a = run_engine(&SynthWorld, sc, TICKS, EngineTiers::BASELINE).unwrap();
        let b = run_engine(&SynthWorld, sc, TICKS, EngineTiers::BASELINE).unwrap();
        assert_eq!(a, b, "{}", sc.name);
    }
}

#[test]
fn every_tier_and_every_bus_equals_the_reference_for_every_scenario() {
    for sc in runnable() {
        let rep = run_matrix(&SynthWorld, sc, TICKS, 4);
        assert!(rep.ok(), "{}", rep.render());
        let ran = rep.ran();
        assert!(ran.contains(&"replay bus=audio-bus"), "{ran:?}");
        assert!(ran.contains(&"replay bus=threaded threads=1"), "{ran:?}");
        let n = rep.reference.as_ref().unwrap().names.len();
        assert!(
            ran.iter()
                .any(|l| l.ends_with(&format!("threads={}", n.min(4)))),
            "{ran:?}"
        );
        // the interpreter and uop rows on both ARM tiers always run
        for l in [
            "engine arm=baseline sharc=uop",
            "engine arm=sb sharc=interp",
            "engine arm=sb sharc=uop",
        ] {
            assert!(ran.contains(&l), "{l} in {ran:?}");
        }
    }
}

#[test]
fn native_rows_are_listed_as_skipped_unless_their_feature_is_on() {
    let rep = run_matrix(&SynthWorld, find("pno-key").unwrap(), 80, 2);
    let skipped = rep.skipped();
    let arm_native = skipped
        .iter()
        .any(|(l, why)| l.contains("arm=sb-native") && why.contains("nord-lle/sb-native"));
    let sharc_native = skipped
        .iter()
        .any(|(l, why)| l.contains("sharc=uop-native") && why.contains("nord-lle/uop-native"));
    assert_eq!(arm_native, !cfg!(feature = "sb-native"), "{skipped:?}");
    assert_eq!(sharc_native, !cfg!(feature = "uop-native"), "{skipped:?}");
    let all = rep
        .rows
        .iter()
        .filter(|r| r.label.starts_with("engine"))
        .count();
    assert_eq!(
        all, 8,
        "9 combinations minus the reference, run or skipped, never dropped"
    );
    assert!(rep.render().contains("equal"));
    assert!(
        rep.render().contains("ARM messages accepted: pno1="),
        "{}",
        rep.render()
    );
    // the tiers really ran: the uop engine took the SHARC steps, the notes say so
    let uop = rep
        .rows
        .iter()
        .find(|r| r.label == "engine arm=baseline sharc=uop")
        .unwrap();
    assert!(
        uop.note.starts_with("uop steps ") && !uop.note.starts_with("uop steps 0%"),
        "{}",
        uop.note
    );
    let interp = rep
        .rows
        .iter()
        .find(|r| r.label == "engine arm=sb sharc=interp")
        .unwrap();
    assert!(interp.note.starts_with("uop steps 0%"), "{}", interp.note);
}

/// A world whose replay differs from the engine (a bus-level bug), to prove the matrix notices.
struct Skewed;
impl World for Skewed {
    fn label(&self) -> String {
        "skewed".into()
    }
    fn fingerprint(&self, sc: &Scenario) -> u64 {
        SynthWorld.fingerprint(sc)
    }
    fn build(&self, sc: &Scenario) -> Result<Built, String> {
        SynthWorld.build(sc)
    }
    fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
        // the replay world has no `fx1`: the graph differs, so the digests must differ
        let mut v = SynthWorld.send_nodes(sc)?;
        v.truncate(1);
        Ok(v)
    }
    fn events(&self, sc: &Scenario, ticks: u64) -> Vec<(u64, LleEvent)> {
        sc.events(ticks)
    }
}

#[test]
fn a_replay_that_differs_is_a_mismatch_not_a_pass() {
    let sc = find("fx-chain").unwrap();
    let rep = run_matrix(&Skewed, sc, TICKS, 2);
    assert!(!rep.ok());
    let bad = rep
        .rows
        .iter()
        .find(|r| r.label == "replay bus=audio-bus")
        .unwrap();
    assert!(
        matches!(&bad.result, RowResult::Failed(e) if e.contains("replay nodes")),
        "{bad:?}"
    );
    // and the engine rows still agree: only the replay is wrong
    assert!(rep
        .rows
        .iter()
        .filter(|r| r.label.starts_with("engine"))
        .all(|r| !matches!(r.result, RowResult::Differs(_))));
}

#[test]
fn a_world_without_send_nodes_skips_the_replays_instead_of_failing() {
    struct NoSend;
    impl World for NoSend {
        fn label(&self) -> String {
            "nosend".into()
        }
        fn fingerprint(&self, sc: &Scenario) -> u64 {
            SynthWorld.fingerprint(sc)
        }
        fn build(&self, sc: &Scenario) -> Result<Built, String> {
            SynthWorld.build(sc)
        }
        fn send_nodes(&self, _: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
            Err(format!("{}: test world", super::NO_SEND_NODES))
        }
    }
    let rep = run_matrix(&NoSend, find("pno-key").unwrap(), 80, 2);
    assert!(rep.ok(), "{}", rep.render());
    assert!(rep
        .skipped()
        .iter()
        .any(|(l, _)| l.starts_with("replay bus=audio-bus")));
}

#[test]
fn a_fault_of_the_engine_is_reported_with_the_scenario_and_tick() {
    struct Faulty;
    impl World for Faulty {
        fn label(&self) -> String {
            "faulty".into()
        }
        fn fingerprint(&self, _: &Scenario) -> u64 {
            0
        }
        fn build(&self, sc: &Scenario) -> Result<Built, String> {
            let mut b = SynthWorld.build(sc)?;
            b.arm = Box::new(crate::arm::FakeArm {
                fail_at: Some(5),
                ..Default::default()
            });
            Ok(b)
        }
        fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
            SynthWorld.send_nodes(sc)
        }
    }
    let e = run_engine(&Faulty, find("idle").unwrap(), 20, EngineTiers::BASELINE).unwrap_err();
    assert!(
        e.contains("idle at tick 5") && e.contains("fake ARM fault"),
        "{e}"
    );
    let rep = run_matrix(&Faulty, find("idle").unwrap(), 20, 1);
    assert!(!rep.ok() && rep.reference.is_none());
    assert!(replay(
        &SynthWorld,
        find("idle").unwrap(),
        &run_engine(
            &SynthWorld,
            find("idle").unwrap(),
            10,
            EngineTiers::BASELINE
        )
        .unwrap(),
        BusKind::Threads(2)
    )
    .is_ok());
}

#[test]
fn a_key_script_changes_the_run_and_the_default_script_does_not() {
    let sc = find("pno-key").unwrap();
    let t = EngineTiers::BASELINE;
    let base = run_engine_keys(&SynthWorld, sc, TICKS, t, &[]).unwrap();
    let same = |s: &str| run_engine_keys(&SynthWorld, sc, TICKS, t, &parse(s).unwrap()).unwrap();
    // the default script (`60:100:ticks/8:5*ticks/8`) is the scenario itself
    assert_eq!(same("60:100:20:100").pin.state, base.pin.state);
    // another velocity or another note is another run: the keys reach the engine
    assert_ne!(same("60:30:20:100").pin.state, base.pin.state);
    assert_ne!(same("72:100:20:100").pin.state, base.pin.state);
    // an empty script is the scenario (run_engine reads the variable, unset here)
    let env = run_engine(&SynthWorld, sc, TICKS, t).unwrap();
    assert_eq!(env.pin.state, base.pin.state);
}
