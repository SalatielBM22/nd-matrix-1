//! One scenario run: the engine with a [`Tap`] on every chip (the reference), and the same
//! recorded ARM message stream replayed on `AudioBus` and on `ThreadedBus` with `n` threads.

use super::digest::StreamDigest;
use super::pin::ScenarioPin;
use super::scenario::Scenario;
use super::tap::{Post, Replay, Shared, Tap};
use super::world::{Built, World};
use crate::engine::{ChipNode, LleEngine, Precision};
use crate::telemetry::LleTierTelemetry;
use crate::tier_chips::TieredChips;
use crate::tiers::EngineTiers;
use nord_core::lle_io::LleInput;
use nord_sharc::runner::audio_bus::{AudioBus, BusNode};
use nord_sharc::runner::threaded_bus::{Config, Placement, ThreadedBus};
use std::collections::BTreeMap;

/// The result of the engine run: the pin, and what the replays need.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub pin: ScenarioPin,
    /// Chip names in bus order.
    pub names: Vec<String>,
    /// The ARM messages each chip accepted, in bus order.
    pub posts: Vec<Vec<Post>>,
    /// Bus ticks (DSP passes) the engine ran.
    pub bus_ticks: u64,
    /// Share of SHARC steps that ran on the uop engine (0 on the interpreter); a measurement of
    /// what the tier really did, deterministic but not part of the pin.
    pub uop_share: f64,
    /// Superblock entries of ARM0 (`None` for a host without tiers).
    pub sb_enters: Option<u64>,
    /// Native ARM code really installed (`Native` requested, feature on, host can run it).
    pub native_active: Option<bool>,
}

/// Puts a [`Tap`] on every chip; the captures come back in bus order. A tap changes no sample.
pub fn tap_chips(chips: TieredChips) -> (TieredChips, Vec<Shared>) {
    let TieredChips { chips, handles } = chips;
    let mut taps = Vec::new();
    let chips = chips
        .into_iter()
        .map(|c| {
            let (tap, cap) = Tap::<dyn BusNode>::new(c.node);
            taps.push(cap);
            ChipNode {
                node: Box::new(tap),
                ..c
            }
        })
        .collect();
    (TieredChips { chips, handles }, taps)
}

/// Runs `sc` for `ticks` ARM ticks on `tiers`. A fault of the engine is an error.
pub fn run_engine(
    world: &dyn World,
    sc: &Scenario,
    ticks: u64,
    tiers: EngineTiers,
) -> Result<Outcome, String> {
    let Built { arm, chips, routes } = world.build(sc)?;
    let (TieredChips { chips, handles }, taps) = tap_chips(chips);
    let mut e = LleEngine::new(arm, chips, routes, Precision::Exact)?;
    e.attach_handles(handles)?;
    e.set_tiers(tiers)?;
    let mut events = world.events(sc, ticks).into_iter().peekable();
    for t in 0..ticks {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        e.step()
            .map_err(|f| format!("{} at tick {t}: {f}", sc.name))?;
    }
    let names = e.node_names().to_vec();
    let caps: Vec<_> = taps.iter().map(Shared::snapshot).collect();
    let mut streams: BTreeMap<String, StreamDigest> = names
        .iter()
        .cloned()
        .zip(caps.iter().map(|c| c.out))
        .collect();
    let report = e.tier_report();
    let host = e.host();
    streams.insert(
        "host".into(),
        StreamDigest::of_stereo(&host.left, &host.right),
    );
    Ok(Outcome {
        pin: ScenarioPin {
            images: world.fingerprint(sc),
            state: e.digest(),
            streams,
        },
        names,
        posts: caps.into_iter().map(|c| c.posts).collect(),
        bus_ticks: e.bus.tick,
        uop_share: report.uop_step_share(),
        sb_enters: report.arm.as_ref().map(|a| a.enters),
        native_active: report.arm.as_ref().map(|a| a.native_active),
    })
}

/// Which bus replays the recorded stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusKind {
    /// `AudioBus::run`, one thread.
    Single,
    /// `ThreadedBus` with `Placement::Threads(n)`.
    Threads(usize),
}

impl BusKind {
    pub fn label(self) -> String {
        match self {
            Self::Single => "bus=audio-bus".into(),
            Self::Threads(n) => format!("bus=threaded threads={n}"),
        }
    }
}

/// Replays `out.posts` on a fresh copy of the chips under `kind` for `out.bus_ticks` ticks and
/// returns the digests of every chip output and of the host buffer (same keys as the pin).
pub fn replay(
    world: &dyn World,
    sc: &Scenario,
    out: &Outcome,
    kind: BusKind,
) -> Result<BTreeMap<String, StreamDigest>, String> {
    let nodes = world.send_nodes(sc)?;
    if nodes.len() != out.names.len() {
        return Err(format!(
            "{} replay nodes for {} chips",
            nodes.len(),
            out.names.len()
        ));
    }
    let routes = world.build(sc)?.routes;
    let mut taps = Vec::new();
    let nodes: Vec<Box<dyn BusNode + Send>> = nodes
        .into_iter()
        .zip(&out.posts)
        .map(|(n, posts)| {
            let r = Replay::<dyn BusNode + Send>::new(n, posts.clone());
            let (tap, cap) = Tap::<dyn BusNode + Send>::new(Box::new(r));
            taps.push(cap);
            Box::new(tap) as Box<dyn BusNode + Send>
        })
        .collect();
    let host = match kind {
        BusKind::Single => {
            let plain: Vec<Box<dyn BusNode>> = nodes.into_iter().map(|n| n as _).collect();
            let mut b = AudioBus::new(plain, routes)?;
            b.run(u32::try_from(out.bus_ticks).map_err(|e| e.to_string())?)?;
            b.host.clone()
        }
        BusKind::Threads(n) => {
            let cfg = Config {
                placement: Placement::Threads(n),
                ..Config::default()
            };
            let mut b = ThreadedBus::new(nodes, routes, cfg)?;
            b.run(u32::try_from(out.bus_ticks).map_err(|e| e.to_string())?)?;
            b.host.clone()
        }
    };
    let mut streams: BTreeMap<String, StreamDigest> = out
        .names
        .iter()
        .cloned()
        .zip(taps.iter().map(|t| t.snapshot().out))
        .collect();
    streams.insert(
        "host".into(),
        StreamDigest::of_stereo(&host.left, &host.right),
    );
    Ok(streams)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::scenario::find;
    use crate::golden::synth::SynthWorld;

    #[test]
    fn replays_reproduce_the_engine_on_every_bus_and_notice_a_tampered_stream() {
        let sc = find("fx-chain").unwrap();
        let o = run_engine(&SynthWorld, sc, 120, EngineTiers::BASELINE).unwrap();
        for kind in [BusKind::Single, BusKind::Threads(1), BusKind::Threads(3)] {
            assert_eq!(
                replay(&SynthWorld, sc, &o, kind).unwrap(),
                o.pin.streams,
                "{}",
                kind.label()
            );
        }
        let mut cut = o.clone();
        cut.posts[0].truncate(2);
        let got = replay(&SynthWorld, sc, &cut, BusKind::Single).unwrap();
        assert_ne!(
            got["pno1"], o.pin.streams["pno1"],
            "fewer messages, another stream"
        );
        let mut wrong = o.clone();
        wrong.names.pop();
        assert!(replay(&SynthWorld, sc, &wrong, BusKind::Single)
            .unwrap_err()
            .contains("replay nodes"));
    }

    #[test]
    fn tapping_the_chips_keeps_their_order_and_records_each_one() {
        let b = SynthWorld.build(find("fx-chain").unwrap()).unwrap();
        let names: Vec<String> = b.chips.chips.iter().map(|c| c.name.clone()).collect();
        let (tapped, taps) = tap_chips(b.chips);
        assert_eq!(taps.len(), names.len());
        assert_eq!(tapped.handles.len(), names.len());
        let after: Vec<&str> = tapped.chips.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(after, names.iter().map(String::as_str).collect::<Vec<_>>());
        assert!(
            taps.iter().all(|t| t.snapshot().passes == 0),
            "nothing ran yet"
        );
    }

    #[test]
    fn labels_name_the_bus_and_the_thread_count() {
        assert_eq!(BusKind::Single.label(), "bus=audio-bus");
        assert_eq!(BusKind::Threads(2).label(), "bus=threaded threads=2");
    }

    #[test]
    fn the_outcome_records_what_the_tiers_did() {
        let sc = find("pno-key").unwrap();
        let on = EngineTiers {
            arm: crate::tiers::ArmTier::Superblock,
            sharc: crate::tiers::SharcTier::Uop,
        };
        let o = run_engine(&SynthWorld, sc, 80, on).unwrap();
        assert!(o.uop_share > 0.5, "{}", o.uop_share);
        let base = run_engine(&SynthWorld, sc, 80, EngineTiers::BASELINE).unwrap();
        assert_eq!(base.uop_share, 0.0);
        assert_eq!(base.pin, o.pin, "and the pin is the same");
    }
}
