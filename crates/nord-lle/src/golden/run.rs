//! One scenario run: the engine with a [`Tap`] on every chip (the reference), and the same
//! recorded ARM message stream replayed on `AudioBus` and on `ThreadedBus` with `n` threads.

use super::digest::StreamDigest;
use super::pin::ScenarioPin;
use super::scenario::Scenario;
use super::tap::{LinkWrite, Post, Replay, Shared, Tap};
use super::world::{Built, World};
use crate::engine::{ChipNode, LleEngine, Precision};
use crate::telemetry::LleTierTelemetry;
use crate::tier_chips::TieredChips;
use crate::tiers::{EngineTiers, SharcTier};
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
    /// The link writes of each chip ([`super::tap::Capture::links`]).
    pub links: Vec<Vec<LinkWrite>>,
    /// Bus ticks (DSP passes) the engine ran.
    pub bus_ticks: u64,
    /// The host stereo buffer of the run (DSP frame rate), for `lle_golden --wav`.
    pub host: nord_sharc::runner::audio_bus::Stereo,
    /// The output frames of each chip, in bus order (same order as `names`).
    pub frames: Vec<Vec<nord_sharc::runner::audio_bus::Frame>>,
    /// Share of SHARC steps that ran on the uop engine (0 on the interpreter); a measurement of
    /// what the tier really did, deterministic but not part of the pin.
    pub uop_share: f64,
    /// What each node ran, in bus order (deterministic counts, wall times of this run; not part
    /// of the pin).
    pub node_runs: Vec<NodeRun>,
    /// Superblock entries of ARM0 (`None` for a host without tiers).
    pub sb_enters: Option<u64>,
    /// Native ARM code really installed (`Native` requested, feature on, host can run it).
    pub native_active: Option<bool>,
}

/// What one DSP node did in a run.
#[derive(Clone, Debug)]
pub struct NodeRun {
    pub name: String,
    /// The tier the node really ran (SY and SMP stay on the interpreter).
    pub tier: SharcTier,
    /// Steps run as uop blocks, and steps run one by one with `Core::step`.
    pub uop_steps: u64,
    pub single_steps: u64,
    /// Passes timed, and their mean and median wall time in ns (message delivery, pass, output).
    pub passes: u64,
    pub mean_ns: u64,
    pub p50_ns: u64,
}

/// Equal when the deterministic part is: the wall times of two runs never are.
impl PartialEq for NodeRun {
    fn eq(&self, o: &Self) -> bool {
        (
            &self.name,
            self.tier,
            self.uop_steps,
            self.single_steps,
            self.passes,
        ) == (&o.name, o.tier, o.uop_steps, o.single_steps, o.passes)
    }
}

/// Puts a [`Tap`] on every chip; the [`Shared`] captures come back in chip order.
pub fn tap_chips(chips: Vec<ChipNode>) -> (Vec<ChipNode>, Vec<Shared>) {
    let mut taps = Vec::new();
    let chips = chips
        .into_iter()
        .map(|c| {
            let (tap, cap) = Tap::<dyn BusNode>::new(c.node);
            cap.record();
            taps.push(cap);
            ChipNode {
                node: Box::new(tap),
                ..c
            }
        })
        .collect();
    (chips, taps)
}

/// Runs `sc` for `ticks` ARM ticks on `tiers`. A fault of the engine is an error.
pub fn run_engine(
    world: &dyn World,
    sc: &Scenario,
    ticks: u64,
    tiers: EngineTiers,
) -> Result<Outcome, String> {
    run_engine_keys(world, sc, ticks, tiers, &super::keys_inject::from_env()?)
}

/// [`run_engine`] with the `NS4_LLE_KEYS` script given (empty: the scenario's own notes).
pub fn run_engine_keys(
    world: &dyn World,
    sc: &Scenario,
    ticks: u64,
    tiers: EngineTiers,
    keys: &[super::keys_inject::Key],
) -> Result<Outcome, String> {
    let Built { arm, chips, routes } = world.build(sc)?;
    let TieredChips { chips, handles } = chips;
    let (chips, taps) = tap_chips(chips);
    let mut e = LleEngine::new(arm, chips, routes, Precision::Exact)?;
    e.attach_handles(handles)?;
    e.set_tiers(tiers)?;
    super::synth_tap::apply(world, &mut e)?;
    super::master_clock::apply(world, &mut e)?;
    if let Some(npno) = world.smp_flash(sc) {
        e.bind_smp(npno)
            .map_err(|f| format!("{}: smp flash: {f}", sc.name))?;
    }
    for w in super::keys_inject::late_warnings(keys, ticks) {
        eprintln!("{}: {w}", sc.name);
    }
    if let Some(w) = super::keys_inject::velocity_warning(keys, sc.velocity) {
        eprintln!("{}: {w}", sc.name);
    }
    let scripted = super::keys_inject::replace(world.events(sc, ticks), keys);
    let mut events = super::cc_inject::merge(scripted, &super::cc_inject::from_env()?)
        .into_iter()
        .peekable();
    let mut trace = super::dm_dump::Trace::from_env()?;
    let trace_at: Vec<usize> = match &trace {
        Some(tr) => {
            let names = e.node_names();
            tr.ranges
                .iter()
                .map(|r| {
                    names.iter().position(|n| *n == r.name).ok_or_else(|| {
                        format!("NS4_LLE_DM_TRACE: no chip {:?} in {names:?}", r.name)
                    })
                })
                .collect::<Result<_, _>>()?
        }
        None => Vec::new(),
    };
    let rwatch = super::rwatch::from_env()?;
    let rwatch_at = match &rwatch {
        Some(w) => {
            let at = e
                .node_names()
                .iter()
                .position(|n| *n == w.name)
                .ok_or_else(|| format!("NS4_LLE_DM_RWATCH: no chip {:?}", w.name))?;
            if let Some(c) = e.bus.nodes_mut()[at].core_mut() {
                w.apply(c);
            }
            at
        }
        None => 0,
    };
    let pc_trace = super::pc_trace::from_env()?;
    let pc_trace_at = match &pc_trace {
        Some(t) => {
            let at = e
                .node_names()
                .iter()
                .position(|n| *n == t.name)
                .ok_or_else(|| format!("NS4_LLE_PC_TRACE: no chip {:?}", t.name))?;
            if let Some(c) = e.bus.nodes_mut()[at].core_mut() {
                t.apply(c);
            }
            at
        }
        None => 0,
    };
    if let Ok(spec) = std::env::var("NS4_LLE_CORE_ALIAS") {
        let opts = crate::core_alias::parse_opts(
            &std::env::var("NS4_LLE_CORE_ALIAS_OPTS").unwrap_or_default(),
        )?;
        e.set_core_alias_opts(&crate::core_alias::parse(&spec)?, opts)?;
    }
    if let Ok(spec) = std::env::var("NS4_LLE_STRIP_TX") {
        e.set_strip_tx(&crate::strip_tx::parse(&spec)?)?;
    }
    let pokes = super::dm_dump::pokes_from_env()?;
    let poke_at: Vec<usize> = {
        let names = e.node_names();
        pokes
            .iter()
            .map(|p| {
                names
                    .iter()
                    .position(|n| *n == p.name)
                    .ok_or_else(|| format!("NS4_LLE_DM_POKE: no chip {:?} in {names:?}", p.name))
            })
            .collect::<Result<_, _>>()?
    };
    let copies = super::dm_dump::copies_from_env()?;
    let copy_at: Vec<(usize, usize)> = {
        let names = e.node_names();
        let find = |n: &str| {
            names
                .iter()
                .position(|x| x == n)
                .ok_or_else(|| format!("NS4_LLE_DM_COPY: no chip {n:?} in {names:?}"))
        };
        copies
            .iter()
            .map(|c| Ok((find(&c.from)?, find(&c.to)?)))
            .collect::<Result<_, String>>()?
    };
    for t in 0..ticks {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        for (p, &at) in pokes.iter().zip(&poke_at).filter(|(p, _)| p.tick == t) {
            if let Some(c) = e.bus.nodes_mut()[at].core_mut() {
                let _ = c.dm_write(p.addr, p.value);
            }
        }
        e.step()
            .map_err(|f| format!("{} at tick {t}: {f}", sc.name))?;
        for (c, &(from, to)) in copies.iter().zip(&copy_at) {
            let words: Vec<u32> = match e.bus.nodes_mut()[from].core_mut() {
                Some(core) => (0..c.len)
                    .map(|k| core.dm_read(c.from_addr + k).unwrap_or(0))
                    .collect(),
                None => continue,
            };
            if let Some(core) = e.bus.nodes_mut()[to].core_mut() {
                for (k, w) in words.iter().enumerate() {
                    let _ = core.dm_write(c.to_addr + k as u32, *w);
                }
            }
        }
        if let Some(tr) = trace.as_mut() {
            for (r, &at) in tr.ranges.iter().zip(&trace_at) {
                if let Some(c) = e.bus.nodes_mut()[at].core_mut() {
                    let w: Vec<u32> = (0..r.len)
                        .map(|k| c.dm_read(r.base + k).unwrap_or(0))
                        .collect();
                    tr.out.push_str(&format!(
                        "{t} {}
",
                        super::dm_dump::line(r, &w)
                    ));
                }
            }
        }
    }
    if let Some(tr) = &trace {
        tr.finish()?;
    }
    if let (Some(t), Some(c)) = (&pc_trace, e.bus.nodes_mut()[pc_trace_at].core_mut()) {
        t.write(c)?;
    }
    if let (Some(w), Some(c)) = (&rwatch, e.bus.nodes_mut()[rwatch_at].core_mut()) {
        w.write(c)?;
    }
    if let Some(t) = super::router_stats::report(super::router_stats::enabled(), &e.router) {
        eprint!("{t}");
    }
    let names = e.node_names().to_vec();
    for r in super::dm_dump::from_env()? {
        let at = names
            .iter()
            .position(|n| *n == r.name)
            .ok_or_else(|| format!("NS4_LLE_DM_DUMP: no chip {:?} in {names:?}", r.name))?;
        if let Some(c) = e.bus.nodes_mut()[at].core_mut() {
            let w: Vec<u32> = (0..r.len)
                .map(|k| c.dm_read(r.base + k).unwrap_or(0))
                .collect();
            eprintln!("{}", super::dm_dump::line(&r, &w));
        }
    }
    let mut caps: Vec<_> = taps.iter().map(Shared::snapshot).collect();
    let frames = caps
        .iter_mut()
        .map(|c| std::mem::take(&mut c.frames))
        .collect();
    let mut streams: BTreeMap<String, StreamDigest> = names
        .iter()
        .cloned()
        .zip(caps.iter().map(|c| c.out))
        .collect();
    let report = e.tier_report();
    let host = e.host().clone();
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
        links: caps.iter().map(|c| c.links.clone()).collect(),
        posts: caps.into_iter().map(|c| c.posts).collect(),
        bus_ticks: e.bus.tick,
        host,
        frames,
        uop_share: report.uop_step_share(),
        node_runs: report
            .nodes
            .iter()
            .map(|n| NodeRun {
                name: n.name.clone(),
                tier: n.effective,
                uop_steps: n.uop.steps_uop,
                single_steps: n.uop.steps_core_step,
                passes: n.pass.n,
                mean_ns: n.pass.total.checked_div(n.pass.n).unwrap_or(0),
                p50_ns: n.pass.p50,
            })
            .collect(),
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
    replay_with_sy_layers(
        world,
        sc,
        out,
        kind,
        nord_sharc::runner::lle_system::sy_layers_enabled(),
    )
}

/// Like [`replay`], with the opt-in SY layer B/C port routes (`NS4_LLE_SY_LAYERS=1`) passed
/// explicitly so tests do not mutate process-global environment variables.
pub(crate) fn replay_with_sy_layers(
    world: &dyn World,
    sc: &Scenario,
    out: &Outcome,
    kind: BusKind,
    sy_layers: bool,
) -> Result<BTreeMap<String, StreamDigest>, String> {
    let mut nodes = world.send_nodes(sc)?;
    super::synth_tap::apply_nodes(world, &out.names, &mut nodes)?;
    if nodes.len() != out.names.len() {
        return Err(format!(
            "{} replay nodes for {} chips",
            nodes.len(),
            out.names.len()
        ));
    }
    let routes = world.build(sc)?.routes;
    let mut taps = Vec::new();
    let mut flash = world.smp_flash(sc);
    let mut nodes = nodes
        .into_iter()
        .zip(out.names.iter().zip(out.posts.iter().zip(&out.links)))
        .map(|(n, (name, (posts, links)))| {
            let mut r =
                Replay::<dyn BusNode + Send>::new(n, posts.clone()).with_links(links.clone());
            if name == "smp" {
                if let Some(npno) = flash.take() {
                    r = r.with_flash(npno)?;
                }
            }
            let (tap, cap) = Tap::<dyn BusNode + Send>::new(Box::new(r));
            taps.push(cap);
            Ok(Box::new(tap) as Box<dyn BusNode + Send>)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let sy_fx = if sy_layers {
        let sy = out.names.iter().position(|n| n == "sy");
        let fx1 = out.names.iter().position(|n| n == "fx1");
        sy.zip(fx1)
    } else {
        None
    };
    let host = match kind {
        BusKind::Single => {
            let plain: Vec<Box<dyn BusNode>> = nodes.into_iter().map(|n| n as _).collect();
            let mut b = AudioBus::new(plain, routes)?;
            if let Some((sy, fx1)) = sy_fx {
                nord_sharc::runner::lle_system::enable_sy_layer_routes(
                    &mut b,
                    &out.names,
                    &out.names[sy],
                    &out.names[fx1],
                )?;
            }
            b.run(u32::try_from(out.bus_ticks).map_err(|e| e.to_string())?)?;
            b.host.clone()
        }
        BusKind::Threads(n) => {
            let port_routes = if let Some((sy, fx1)) = sy_fx {
                if !nodes[sy].set_layer_ports(true) {
                    return Err(format!(
                        "sy layer routes: {:?} is not an SY node",
                        out.names[sy]
                    ));
                }
                nord_sharc::runner::lle_system::sy_layer_routes(sy, fx1).to_vec()
            } else {
                Vec::new()
            };
            let cfg = Config {
                placement: Placement::Threads(n),
                ..Config::default()
            };
            let mut b = ThreadedBus::new_with_port_routes(nodes, routes, &port_routes, cfg)?;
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

    #[test]
    fn replay_routes_sy_layer_b_and_c_to_fx1_when_enabled() {
        use nord_sharc::runner::audio_bus::{Dest, Frame, Route};
        use nord_sharc::runner::audio_bus_node::{LAYER_B_FX_PORT, LAYER_C_FX_PORT};
        use nord_sharc::runner::audio_bus_sy::{SY_LAYER_B_PORT, SY_LAYER_C_PORT};

        struct FakeSy {
            layer_ports: bool,
            b: Vec<Frame>,
            c: Vec<Frame>,
        }
        impl BusNode for FakeSy {
            fn in_frames(&self) -> usize {
                0
            }
            fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
                if self.layer_ports {
                    self.b = vec![[0.25, -0.25]];
                    self.c = vec![[0.5, -0.5]];
                } else {
                    self.b.clear();
                    self.c.clear();
                }
                Ok(vec![[0.0, 0.0]])
            }
            fn port_output(&self, port: u32) -> &[Frame] {
                match port {
                    SY_LAYER_B_PORT => &self.b,
                    SY_LAYER_C_PORT => &self.c,
                    _ => &[],
                }
            }
            fn set_layer_ports(&mut self, on: bool) -> bool {
                self.layer_ports = on;
                true
            }
        }
        struct FakeFx;
        impl BusNode for FakeFx {
            fn in_frames(&self) -> usize {
                1
            }
            fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
                Ok(input.to_vec())
            }
            fn run_pass_with_ports(
                &mut self,
                input: &[Frame],
                ports: &[(u32, &[Frame])],
            ) -> Result<Vec<Frame>, String> {
                let mut out = input[0];
                for &(id, frames) in ports {
                    let g = match id {
                        LAYER_B_FX_PORT => 1.0,
                        LAYER_C_FX_PORT => 2.0,
                        _ => 0.0,
                    };
                    out[0] += g * frames[0][0];
                    out[1] += g * frames[0][1];
                }
                Ok(vec![out])
            }
        }
        struct SilentArm;
        impl crate::arm::ArmHost for SilentArm {
            fn tick(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn take_messages(&mut self, _: &mut Vec<nord_arm::machine::system::Message>) {}
            fn midi(&mut self, _: &[u8]) {}
        }
        struct LayerWorld;
        impl World for LayerWorld {
            fn label(&self) -> String {
                "layer-world".into()
            }
            fn fingerprint(&self, _: &Scenario) -> u64 {
                0
            }
            fn build(&self, _: &Scenario) -> Result<Built, String> {
                Ok(Built {
                    arm: Box::new(SilentArm),
                    chips: TieredChips {
                        chips: vec![],
                        handles: vec![],
                    },
                    routes: vec![
                        Route {
                            from: 0,
                            to: Dest::Node(1),
                            gain: 1.0,
                        },
                        Route {
                            from: 1,
                            to: Dest::Host,
                            gain: 1.0,
                        },
                    ],
                })
            }
            fn send_nodes(&self, _: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
                Ok(vec![
                    Box::new(FakeSy {
                        layer_ports: false,
                        b: Vec::new(),
                        c: Vec::new(),
                    }),
                    Box::new(FakeFx),
                ])
            }
        }
        let sc = find("idle").unwrap();
        let make_out = |sy_layers: bool| {
            let chips = vec![
                ChipNode {
                    comm: crate::engine::SY_COMM,
                    core: 0,
                    name: "sy".into(),
                    node: Box::new(FakeSy {
                        layer_ports: false,
                        b: Vec::new(),
                        c: Vec::new(),
                    }),
                },
                ChipNode {
                    comm: crate::engine::FX_COMM,
                    core: 1,
                    name: "fx1".into(),
                    node: Box::new(FakeFx),
                },
            ];
            let (chips, taps) = tap_chips(chips);
            let routes = LayerWorld.build(sc).unwrap().routes;
            let mut e = LleEngine::new_with_sy_layers(
                SilentArm,
                chips,
                routes,
                Precision::Exact,
                sy_layers,
            )
            .unwrap();
            for _ in 0..8 {
                e.step().unwrap();
            }
            let names = e.node_names().to_vec();
            let caps: Vec<_> = taps.iter().map(Shared::snapshot).collect();
            let host = e.host().clone();
            let mut streams: BTreeMap<String, StreamDigest> = names
                .iter()
                .cloned()
                .zip(caps.iter().map(|c| c.out))
                .collect();
            streams.insert(
                "host".into(),
                StreamDigest::of_stereo(&host.left, &host.right),
            );
            Outcome {
                pin: ScenarioPin {
                    images: 0,
                    state: e.digest(),
                    streams,
                },
                names,
                links: caps.iter().map(|c| c.links.clone()).collect(),
                posts: caps.into_iter().map(|c| c.posts).collect(),
                bus_ticks: e.bus.tick,
                host,
                frames: Vec::new(),
                uop_share: 0.0,
                node_runs: Vec::new(),
                sb_enters: None,
                native_active: None,
            }
        };
        let off = make_out(false);
        let on = make_out(true);
        assert!(off.pin.streams["host"].silent());
        assert!(!on.pin.streams["host"].silent());
        for kind in [BusKind::Single, BusKind::Threads(1), BusKind::Threads(2)] {
            assert_eq!(
                replay_with_sy_layers(&LayerWorld, sc, &off, kind, false).unwrap(),
                off.pin.streams,
                "off {}",
                kind.label()
            );
            assert_eq!(
                replay_with_sy_layers(&LayerWorld, sc, &on, kind, true).unwrap(),
                on.pin.streams,
                "on {}",
                kind.label()
            );
        }
    }
}
