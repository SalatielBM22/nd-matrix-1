//! A [`World`] is everything a scenario needs to run: a fresh ARM host, tier-capable chips and
//! routes for the engine, and the same chips as `Send` nodes for the bus replays. The firmware
//! world (`fw.rs`) reads local images; the synthetic world (`synth.rs`) needs nothing, so the
//! harness logic is tested everywhere.

use super::scenario::Scenario;
use crate::arm::ArmHost;
use crate::tier_chips::TieredChips;
use nord_core::lle_io::LleEvent;
use nord_sharc::runner::audio_bus::{BusNode, Route};

/// What one engine run is built from.
pub struct Built {
    pub arm: Box<dyn ArmHost>,
    pub chips: TieredChips,
    pub routes: Vec<Route>,
}

/// The source of a scenario's engine and bus nodes. Every call returns fresh state.
pub trait World {
    /// Shown in reports (`synthetic`, or the image directory).
    fn label(&self) -> String;
    /// FNV-1a over what the run loads (the image bytes); a pin made on other images says so.
    fn fingerprint(&self, sc: &Scenario) -> u64;
    /// ARM host, chips and routes for the engine.
    fn build(&self, sc: &Scenario) -> Result<Built, String>;
    /// The same chips (same order as `build`) as `Send` nodes for `AudioBus` / `ThreadedBus`, or
    /// why this world cannot supply them.
    fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String>;
    /// The `.npno` served to the SMP chip as its flash (`LleEngine::bind_smp`, the page refill), if
    /// the scenario binds a piano. The engine run only: `Replay` does not record the refill's core
    /// writes (`golden-audio.md` s17).
    fn smp_flash(&self, _sc: &Scenario) -> Option<Vec<u8>> {
        None
    }
    /// Whether the run adds the synth voice channel records of the tone chips to their output
    /// (`golden::synth_tap`, `NS4_LLE_SYNTH_TAP`). Default off: pins and digests stay as they are.
    fn synth_tap(&self) -> bool {
        false
    }
    /// Whether the run returns the Master Clock position to the ARM, so an arpeggiator steps
    /// (`golden::master_clock`, `NS4_LLE_MASTER_CLOCK`). Default off.
    fn master_clock(&self) -> bool {
        false
    }
    /// Input of the run; the default is the scenario's own note script.
    fn events(&self, sc: &Scenario, ticks: u64) -> Vec<(u64, LleEvent)> {
        sc.events(ticks)
    }
}

/// FNV-1a 64 over `parts`, each prefixed with its length so `[a, b]` differs from `[ab]`.
pub fn fingerprint<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |b: u8| h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    for p in parts {
        (p.len() as u64)
            .to_le_bytes()
            .into_iter()
            .for_each(&mut mix);
        p.iter().copied().for_each(&mut mix);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_sees_content_and_part_boundaries() {
        let a = fingerprint([&b"ab"[..], b"c"]);
        assert_eq!(a, fingerprint([&b"ab"[..], b"c"]));
        assert_ne!(a, fingerprint([&b"a"[..], b"bc"]));
        assert_ne!(a, fingerprint([&b"abc"[..]]));
        assert_ne!(fingerprint([&b"x"[..]]), fingerprint([&b"y"[..]]));
    }
}
