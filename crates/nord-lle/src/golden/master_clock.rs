//! Opt-in Master Clock return for the golden path (`NS4_LLE_MASTER_CLOCK=1`, default OFF).
//!
//! An arpeggiator layer with Master Clock sync is stepped by the position that PNO core 1
//! accumulates and the ARM reads back over SPI (`docs/research/lle-synth-voice-path.md`). The ARM
//! of a golden run answers that read from a RAM model, so the position never moves and no synth
//! key word is sent. `lle_engine_run --master-clock` already copies the position
//! (`return_feed::Feed::master_clock`); this module lets a [`World`] ask the golden run for the
//! same feed (`docs/research/lle-arp-census.md`, D445).
//!
//! * `ASSUMED`: the per-tick shadow copy stands in for a live return layer, and the read hook is
//!   the OS v1.66 literal `return_feed::SPI_WORD_READ`.
//! * Pins, fingerprints and default digests are unchanged when the flag is off (D22).

use super::world::World;
use crate::arm::ArmHost;
use crate::engine::LleEngine;
use crate::return_feed::Feed;

/// Environment variable read by [`super::fw::FirmwareWorld`] (strict `1`/`true`/`yes`).
pub const MASTER_CLOCK_ENV: &str = "NS4_LLE_MASTER_CLOCK";

/// True when [`MASTER_CLOCK_ENV`] asks for the feed.
pub fn enabled() -> bool {
    super::synth_tap::parse_env(std::env::var(MASTER_CLOCK_ENV).ok().as_deref())
}

/// Turns the feed on when `world` asks for it. A scenario that does not load the clock chip has
/// no position to feed and is left as it is.
pub fn apply<A: ArmHost>(world: &dyn World, e: &mut LleEngine<A>) -> Result<(), String> {
    let feed = Feed::master_clock();
    if !world.master_clock() || !e.node_names().contains(&feed.node) {
        return Ok(());
    }
    e.set_return_feed(&[feed])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::run::run_engine;
    use crate::golden::scenario::{find, Scenario};
    use crate::golden::synth::SynthWorld;
    use crate::golden::world::Built;
    use crate::return_feed::{MASTER_CLOCK_WORDS, PNO_COMM, PNO_CORE1};
    use crate::tiers::EngineTiers;
    use nord_arm::machine::system::Message;
    use nord_sharc::runner::audio_bus::BusNode;
    use std::sync::{Arc, Mutex};

    type Fed = Arc<Mutex<Vec<(u32, u32, u32)>>>;

    /// An ARM that only records what the engine offers to its SPI return shadow.
    struct ShadowArm(Fed);

    impl ArmHost for ShadowArm {
        fn tick(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn take_messages(&mut self, _out: &mut Vec<Message>) {}
        fn midi(&mut self, _bytes: &[u8]) {}
        fn feed_return(&mut self, chip: u32, core: u32, dm: u32, _word: u32) -> bool {
            self.0.lock().unwrap().push((chip, core, dm));
            true
        }
    }

    struct ShadowWorld {
        clock: bool,
        fed: Fed,
    }

    impl World for ShadowWorld {
        fn label(&self) -> String {
            "shadow-world".into()
        }
        fn fingerprint(&self, sc: &Scenario) -> u64 {
            SynthWorld.fingerprint(sc)
        }
        fn build(&self, sc: &Scenario) -> Result<Built, String> {
            let b = SynthWorld.build(sc)?;
            Ok(Built {
                arm: Box::new(ShadowArm(self.fed.clone())),
                ..b
            })
        }
        fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
            SynthWorld.send_nodes(sc)
        }
        fn master_clock(&self) -> bool {
            self.clock
        }
    }

    fn fed_by(name: &str, clock: bool) -> Vec<(u32, u32, u32)> {
        let w = ShadowWorld {
            clock,
            fed: Fed::default(),
        };
        run_engine(&w, find(name).unwrap(), 2, EngineTiers::BASELINE).unwrap();
        let fed = w.fed.lock().unwrap().clone();
        fed
    }

    #[test]
    fn the_world_flag_feeds_the_clock_words_every_tick_and_default_off_feeds_nothing() {
        assert!(fed_by("pno-key", false).is_empty());
        let one_tick = MASTER_CLOCK_WORDS.map(|w| (PNO_COMM, PNO_CORE1, w));
        assert_eq!(fed_by("pno-key", true), [one_tick, one_tick].concat());
    }

    #[test]
    fn a_scenario_without_the_clock_chip_runs_unfed() {
        assert!(fed_by("org-key", true).is_empty());
    }

    #[test]
    fn the_synthetic_world_never_asks_for_the_feed() {
        assert!(!SynthWorld.master_clock());
        assert_eq!(MASTER_CLOCK_ENV, "NS4_LLE_MASTER_CLOCK");
    }
}
