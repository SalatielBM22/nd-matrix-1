//! Opt-in synth voice tap for the golden path (`NS4_LLE_SYNTH_TAP=1`, default OFF).
//!
//! `lle_golden` never adds the synth voice channel records `DM(0xC1F89 + 0x36 c)` of PNO core 2
//! to a lane, so 187 of the 351 silent census programs are digital silence there
//! (`docs/research/lle-silent-programs.md`). `lle_engine_run --synth-tap` already adds them
//! (`LleEngine::set_synth_voice_tap`); this module lets a [`World`] ask the golden run for the
//! same tap.
//!
//! * `ASSUMED`: the tap is a unity-gain stand-in (2:1 decimation by pair averaging, no layer
//!   gain, pan or mix; `nord_sharc::runner::audio_bus_voice`). Peaks and levels measured
//!   with it are **not** parity numbers and do not rank programs; only shape is meaningful. What would confirm it: the real firmware gain
//!   path (OQ70, bean ns4-y6wg).
//! * The pins, fingerprints and every default digest are unchanged when the flag is off: the
//!   flag adds one part to the firmware fingerprint only when set (D22).

use super::world::World;
use crate::arm::ArmHost;
use crate::engine::LleEngine;
use nord_sharc::runner::audio_bus::BusNode;

/// Environment variable read by [`super::fw::FirmwareWorld`] (strict `1`/`true`/`yes`, like
/// `NS4_LLE_BOOT_PORTS`).
pub const SYNTH_TAP_ENV: &str = "NS4_LLE_SYNTH_TAP";

/// The tone chips whose voice records the tap adds (the same pair as `lle_engine_run`).
pub const TONE_NODES: [&str; 2] = ["pno2", "org2"];

/// Strict parser for [`SYNTH_TAP_ENV`]: `1`, `true` or `yes` (ASCII case-insensitive, trimmed).
pub fn parse_env(value: Option<&str>) -> bool {
    crate::boot_ports::parse_env(value)
}

/// True when [`SYNTH_TAP_ENV`] asks for the tap.
pub fn enabled() -> bool {
    parse_env(std::env::var(SYNTH_TAP_ENV).ok().as_deref())
}

/// Opts the tone nodes of `e` in when `world` asks for the tap; a no-op otherwise.
pub fn apply<A: ArmHost>(world: &dyn World, e: &mut LleEngine<A>) -> Result<(), String> {
    if !world.synth_tap() {
        return Ok(());
    }
    let tone: Vec<&str> = TONE_NODES
        .into_iter()
        .filter(|n| e.node_names().iter().any(|x| x == n))
        .collect();
    e.set_synth_voice_tap(&tone)
}

/// Same opt-in for the `Send` nodes of a replay (`names` in bus order).
pub fn apply_nodes(
    world: &dyn World,
    names: &[String],
    nodes: &mut [Box<dyn BusNode + Send>],
) -> Result<(), String> {
    if !world.synth_tap() {
        return Ok(());
    }
    for (n, node) in names.iter().zip(nodes.iter_mut()) {
        if TONE_NODES.contains(&n.as_str()) && !node.set_voice_tap(true) {
            return Err(format!("synth tap: {n:?} is not a core node"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::run::{run_engine, Outcome};
    use crate::golden::scenario::{find, Scenario};
    use crate::golden::synth::SynthWorld;
    use crate::golden::world::Built;
    use crate::tiers::EngineTiers;
    use nord_arm::machine::system::Message;
    use nord_sharc::runner::audio_bus_voice::{VOICE_BASE, VOICE_STRIDE};

    /// Writes one voice channel record (8 words of 0.25) into the DM of every tone core on the
    /// first note: the stand-in for a synth voice that ends in `DM(0xC1F89..)` and not in a lane.
    #[derive(Default)]
    struct VoiceArm {
        pending: Vec<Message>,
    }

    impl ArmHost for VoiceArm {
        fn tick(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn take_messages(&mut self, out: &mut Vec<Message>) {
            out.append(&mut self.pending);
        }
        fn midi(&mut self, bytes: &[u8]) {
            if bytes.first().is_some_and(|s| s & 0xF0 == 0x90) {
                for comm in [1u8, 2] {
                    for k in 0..8u32 {
                        self.pending.push(Message {
                            path: 2,
                            comm,
                            word1: [0x2800_0000u32, 0x2880_0000][usize::from(comm) - 1]
                                + 4 * (VOICE_BASE + VOICE_STRIDE + k),
                            word2: 0.25f32.to_bits(),
                            pc: 0,
                            age: 0,
                        });
                    }
                }
            }
        }
    }

    /// The synthetic chips behind the voice-writing ARM; `tap` is what the world asks for.
    struct VoiceWorld {
        tap: bool,
    }

    impl World for VoiceWorld {
        fn label(&self) -> String {
            "voice-world".into()
        }
        fn fingerprint(&self, sc: &Scenario) -> u64 {
            SynthWorld.fingerprint(sc)
        }
        fn build(&self, sc: &Scenario) -> Result<Built, String> {
            let b = SynthWorld.build(sc)?;
            Ok(Built {
                arm: Box::<VoiceArm>::default(),
                ..b
            })
        }
        fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
            SynthWorld.send_nodes(sc)
        }
        fn synth_tap(&self) -> bool {
            self.tap
        }
    }

    fn host_peak(o: &Outcome) -> f32 {
        o.host
            .left
            .iter()
            .chain(&o.host.right)
            .fold(0.0, |m, v| m.max(v.abs()))
    }

    #[test]
    fn the_world_flag_adds_the_voice_records_to_the_host_and_default_off_does_not() {
        let sc = find("org-key").unwrap();
        let run = |tap| run_engine(&VoiceWorld { tap }, sc, 400, EngineTiers::BASELINE).unwrap();
        let (off, on) = (run(false), run(true));
        let (off2, on2) = (run(false), run(true));
        assert_eq!(off.pin.state, off2.pin.state, "off is deterministic");
        assert_eq!(on.pin.state, on2.pin.state, "on is deterministic");
        assert!(
            host_peak(&on) > host_peak(&off) + 0.01,
            "tap on {} vs off {}",
            host_peak(&on),
            host_peak(&off)
        );
        assert_ne!(on.pin.streams["org2"], off.pin.streams["org2"]);
    }

    #[test]
    fn the_bus_replays_reproduce_the_tapped_run_on_every_bus() {
        use crate::golden::run::{replay, BusKind};
        let sc = find("org-key").unwrap();
        let w = VoiceWorld { tap: true };
        let on = run_engine(&w, sc, 400, EngineTiers::BASELINE).unwrap();
        for kind in [BusKind::Single, BusKind::Threads(2)] {
            assert_eq!(
                replay(&w, sc, &on, kind).unwrap(),
                on.pin.streams,
                "{}",
                kind.label()
            );
        }
    }

    #[test]
    fn the_env_flag_is_strict_and_the_synthetic_world_never_asks_for_the_tap() {
        assert!(!parse_env(None));
        assert!(!parse_env(Some("0")));
        assert!(!parse_env(Some("maybe")));
        for v in ["1", "true", "YES", " 1 "] {
            assert!(parse_env(Some(v)), "{v}");
        }
        assert!(!SynthWorld.synth_tap());
        assert_eq!(SYNTH_TAP_ENV, "NS4_LLE_SYNTH_TAP");
    }
}
