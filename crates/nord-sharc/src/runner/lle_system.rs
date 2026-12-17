//! Builds a multi-chip LLE system on the [`AudioBus`]: ORG/PNO tone chips and the SY1SY2/SMP
//! sample chips as sources, the FX cores as consumers, the host stereo buffer as the sink (bean
//! `ns4-lle4`; binary `lle_sharc_bus` in `nord-tools`).
//!
//! Node specs `NAME=IMAGE,PRESET[,MSGFILE]` (the presets of [`super::live_presets`]):
//!
//! | Preset | Node | Frames per pass | Runs |
//! |---|---|---|---|
//! | `org`, `pno` | [`CoreNode`], output pointer set 2 pair 0 (`OutTap::Lane`, VERIFIED `pno-full-pass.md` s1) | 2 out | every tick |
//! | `sy`, `smp` | [`SyNode`] (2 audio interrupts per pass) | 2 out | every tick |
//! | `fx1`, `fx2` | [`CoreNode`], input at `FxCore::input_base`, master words out | 4 in, 4 out | every 2nd tick |
//!
//! The tick is the 2-frame period of the tone chips and the FX pass takes 4 frames, so an FX core
//! runs every second tick. VERIFIED: 4 frames per FX pass (`fx_run.rs`) and 2 frames per tone pass
//! (`pno-full-pass.md` s1). ASSUMED: which tone chip feeds which FX input and that Core1 feeds
//! Core2: the routes are the caller's (`A>B[:GAIN]`, `B` = `host`), nothing is wired by default.
use super::audio_bus::{AudioBus, BusNode, Dest, PortRoute, Route};
use super::audio_bus_node::{CoreNode, OutTap, LAYER_B_FX_PORT, LAYER_C_FX_PORT};
use super::audio_bus_sy::{SyNode, SY_LAYER_B_PORT, SY_LAYER_C_PORT};
use super::live_presets::{boot_core, preset_named, Preset};
use super::live_sy::SyModel;
use super::msg::{parse_msg_text, Msg};
use super::pass_sched::{Engine, PassJob};
use super::periph_run::PeriphOpts;
use crate::audio_clock::FRAMES_PER_PASS;
use crate::core::Core;

/// Frames per FX pass and ticks per FX pass.
pub const FX_FRAMES: usize = 4;
pub const FX_EVERY: u32 = 2;
/// Audio interrupts of a sample chip per pass: one interrupt is one frame (VERIFIED,
/// `sy-smp-audio.md` s3), a pass is [`FRAMES_PER_PASS`] frames (`audio_clock`, VERIFIED for PNO
/// core 1, `audio-clock.md`; ASSUMED that SY1SY2 and SMP are run for the same pass period).
pub const SY_ISRS: u32 = FRAMES_PER_PASS;

/// `NAME=IMAGE,PRESET[,MSGFILE]`.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeSpec {
    pub name: String,
    pub image: String,
    pub preset: String,
    pub msgs: Option<String>,
}

impl NodeSpec {
    pub fn parse(s: &str) -> Result<Self, String> {
        let bad = || format!("bad node {s:?} (want NAME=IMAGE,PRESET[,MSGFILE])");
        let (name, rest) = s.split_once('=').ok_or_else(bad)?;
        let f: Vec<&str> = rest.split(',').collect();
        if name.is_empty() || name == "host" || f.len() < 2 || f.len() > 3 || f[0].is_empty() {
            return Err(bad());
        }
        Ok(Self {
            name: name.into(),
            image: f[0].into(),
            preset: f[1].into(),
            msgs: f.get(2).filter(|m| !m.is_empty()).map(|m| m.to_string()),
        })
    }
}

/// `FROM>TO[:GAIN]` with `TO` a node name or `host`, resolved against `names`.
pub fn parse_route(s: &str, names: &[String]) -> Result<Route, String> {
    let bad = || format!("bad route {s:?} (want FROM>TO[:GAIN], TO a node or host)");
    let (from, rest) = s.split_once('>').ok_or_else(bad)?;
    let (to, gain) = match rest.split_once(':') {
        Some((t, g)) => (t, g.parse::<f32>().map_err(|_| bad())?),
        None => (rest, 1.0),
    };
    let idx = |n: &str| {
        names
            .iter()
            .position(|x| x == n)
            .ok_or_else(|| format!("route {s:?}: no node named {n:?}"))
    };
    Ok(Route {
        from: idx(from)?,
        to: if to == "host" {
            Dest::Host
        } else {
            Dest::Node(idx(to)?)
        },
        gain,
    })
}

/// Boots the chip of `spec` from its flat SRAM `data` and wraps it as a bus node.
pub fn build_node(
    spec: &NodeSpec,
    data: &[u8],
    msgs: &str,
    engine: Engine,
) -> Result<Box<dyn BusNode>, String> {
    let preset =
        preset_named(&spec.preset).ok_or_else(|| format!("unknown preset {:?}", spec.preset))?;
    let core = boot_core(data, &preset, &PeriphOpts::default())?;
    wrap_node(&spec.name, core, &preset, parse_msg_text(msgs)?, engine)
}

/// The SY or SMP model of a bus node. D275: a replay (recorded messages) arrives in groups that
/// need one interrupt, so it bursts; the live engine bursts the boot, then paces (D283).
pub fn node_model(smp: bool, replay: bool) -> SyModel {
    let m = if smp {
        SyModel::smp(SY_ISRS)
    } else {
        SyModel::new(SY_ISRS)
    };
    if replay {
        m.unpaced()
    } else {
        m.live()
    }
}

/// The bus node of a booted `core` run under `preset` (see the module table).
pub fn wrap_node(
    name: &str,
    core: Core,
    preset: &Preset,
    msgs: Vec<Msg>,
    engine: Engine,
) -> Result<Box<dyn BusNode>, String> {
    if preset.sy {
        let model = node_model(preset.smp, !msgs.is_empty());
        return Ok(Box::new(SyNode::new(name, core, model, msgs, 1)));
    }
    let job = PassJob::from_preset(name, core, preset, msgs, engine);
    Ok(match preset.fx {
        Some(fx) => Box::new(CoreNode::new(
            job,
            Some((fx.input_base, FX_FRAMES)),
            OutTap::of_fx(&fx),
            FX_EVERY,
        )),
        None => Box::new(CoreNode::new(job, None, tone_tap(), 1)),
    })
}

/// The output tap of a tone chip (org, pno, sy, smp presets): lane set 2 pair 0, `DM(0xB015B)`
/// (VERIFIED, `pno-full-pass.md` s1). The first version tapped set 0 and read silence; this shared
/// path also serves `lle_sharc_bus`.
pub fn tone_tap() -> OutTap {
    OutTap::Lane { set: 2, pair: 0 }
}

/// A bus over `nodes` with the `routes` of `route_specs`.
pub fn build_bus(
    names: &[String],
    nodes: Vec<Box<dyn BusNode>>,
    route_specs: &[String],
) -> Result<AudioBus, String> {
    let routes = route_specs
        .iter()
        .map(|r| parse_route(r, names))
        .collect::<Result<Vec<_>, _>>()?;
    AudioBus::new(nodes, routes)
}

/// Opt-in environment flag `NS4_LLE_SY_LAYERS` (`1` / `true` / `on`; default off): routes SY
/// frame words 2..3 (layer B) and 4..5 (layer C) into FX1's layer B and C inputs.
pub fn sy_layers_enabled() -> bool {
    parse_flag(std::env::var("NS4_LLE_SY_LAYERS").ok().as_deref())
}

fn parse_flag(v: Option<&str>) -> bool {
    matches!(
        v.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("1" | "true" | "on")
    )
}

/// Port routes for SY layer B (words 2..3) and layer C (words 4..5) into an FX core's layer B
/// (`+0x08` -> `0xC0460`) and layer C (`+0x10` -> `0xC0468`) inputs.
pub fn sy_layer_routes(sy: usize, fx: usize) -> [PortRoute; 2] {
    [
        PortRoute {
            from: sy,
            from_port: SY_LAYER_B_PORT,
            to: Dest::NodePort {
                node: fx,
                port: LAYER_B_FX_PORT,
            },
            gain: 1.0,
        },
        PortRoute {
            from: sy,
            from_port: SY_LAYER_C_PORT,
            to: Dest::NodePort {
                node: fx,
                port: LAYER_C_FX_PORT,
            },
            gain: 1.0,
        },
    ]
}

/// Opts `sy_name` into per-layer output ports and routes its layer B and C pairs to `fx_name`
/// on `bus`. Default `build_bus` leaves them unwired.
pub fn enable_sy_layer_routes(
    bus: &mut AudioBus,
    names: &[String],
    sy_name: &str,
    fx_name: &str,
) -> Result<(), String> {
    let find = |n: &str| {
        names
            .iter()
            .position(|x| x == n)
            .ok_or_else(|| format!("sy layer routes: no node named {n:?}"))
    };
    let sy = find(sy_name)?;
    let fx = find(fx_name)?;
    if !bus.nodes_mut()[sy].set_layer_ports(true) {
        return Err(format!("sy layer routes: {sy_name:?} is not an SY node"));
    }
    for r in sy_layer_routes(sy, fx) {
        bus.add_port_route(r)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_replay_node_bursts_for_good_and_a_live_node_paces_after_the_boot() {
        for smp in [false, true] {
            let mut r = node_model(smp, true);
            r.feeds = 10_000;
            assert_eq!(r.effective_pace(), 0);
            let mut l = node_model(smp, false);
            assert_eq!(l.effective_pace(), 0);
            l.feeds = crate::runner::live_sy::BOOT_LOG_FEEDS;
            assert_eq!(l.effective_pace(), crate::runner::live_sy::DEFAULT_PACE);
        }
    }

    use super::*;

    fn names() -> Vec<String> {
        vec!["org".into(), "fx1".into()]
    }

    #[test]
    fn node_specs_and_routes_parse() {
        let s = NodeSpec::parse("fx1=a.bin,fx1,m.script").unwrap();
        assert_eq!(
            (s.name.as_str(), s.image.as_str(), s.preset.as_str()),
            ("fx1", "a.bin", "fx1")
        );
        assert_eq!(s.msgs.as_deref(), Some("m.script"));
        assert_eq!(NodeSpec::parse("o=i.bin,org").unwrap().msgs, None);
        for bad in ["x", "=a,org", "host=a,org", "o=a", "o=a,org,m,x", "o=,org"] {
            assert!(NodeSpec::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(
            parse_route("org>fx1:0.5", &names()),
            Ok(Route {
                from: 0,
                to: Dest::Node(1),
                gain: 0.5
            })
        );
        assert_eq!(parse_route("fx1>host", &names()).unwrap().to, Dest::Host);
        for bad in ["org", "org>nope", "nope>host", "org>fx1:x"] {
            assert!(parse_route(bad, &names()).is_err(), "{bad}");
        }
    }

    #[test]
    fn presets_become_the_right_node_kinds() {
        let data = vec![0u8; 0x24_0000 + 64];
        let kind = |p: &str| {
            let preset = preset_named(p).unwrap();
            let n = wrap_node("n", Core::new(&data), &preset, vec![], Engine::Interp).unwrap();
            (n.in_frames(), n.every())
        };
        assert!(
            matches!(tone_tap(), OutTap::Lane { set: 2, pair: 0 }),
            "tone chips tap output lane set 2 pair 0"
        );
        assert_eq!(kind("org"), (0, 1));
        assert_eq!(kind("pno"), (0, 1));
        assert_eq!(kind("sy"), (0, 1));
        assert_eq!(kind("smp"), (0, 1));
        assert_eq!(kind("fx1"), (4, 2));
        assert_eq!(kind("fx2"), (4, 2));
        let spec = |p: &str| NodeSpec::parse(&format!("n={p}.bin,{p}")).unwrap();
        assert!(build_node(&spec("nope"), &data, "", Engine::Interp).is_err());
        assert!(build_node(&spec("org"), &data, "--msg", Engine::Interp).is_err());
    }

    #[test]
    fn a_bus_needs_resolvable_routes() {
        let b = build_bus(&names(), vec![], &["org>fx1".to_string()]);
        assert!(b.is_err(), "two names but no nodes");
    }

    #[test]
    fn sy_layers_flag_is_opt_in_and_routes_layer_pairs_to_fx_inputs() {
        assert!(!parse_flag(None) && !parse_flag(Some("0")) && !parse_flag(Some("false")));
        assert!(parse_flag(Some("1")) && parse_flag(Some("true")) && parse_flag(Some("ON")));

        let mut data = vec![0u8; 0x24_0000 + 2 * 12 * 20];
        for v in 0..20usize {
            let at = 0x24_0000 + 2 * 12 * v;
            for (k, p) in [0x0bbeu16, 1, 1].iter().enumerate() {
                data[at + 2 * k..at + 2 * k + 2].copy_from_slice(&p.to_le_bytes());
            }
        }
        let mut sy_core = Core::new(&data);
        sy_core.pc = 0x12_0000 + 3 * 100;
        sy_core.mode1 |= 1 << 12;
        sy_core.write_ureg(0x7D, 1 << 10);
        sy_core.dm_write(0x9_32CA + 2, 0.25f32.to_bits()).unwrap();
        sy_core
            .dm_write(0x9_32CA + 3, (-0.25f32).to_bits())
            .unwrap();
        sy_core.dm_write(0x9_32CA + 4, 0.5f32.to_bits()).unwrap();
        sy_core.dm_write(0x9_32CA + 5, (-0.5f32).to_bits()).unwrap();

        let sy_node = SyNode::new("sy", sy_core, SyModel::new(2), vec![], 1);
        let fx_preset = preset_named("fx1").unwrap();
        let fx_cfg = fx_preset.fx.unwrap();
        let mut fx_core =
            crate::core::support::core_with(&[0x9004, 0x0000, 0x06be, 0x0012, 0x0000]);
        fx_core.i[0] = 0xC_02C1;
        let fx_job = PassJob {
            name: "fx1".into(),
            core: fx_core,
            cfg: crate::runner::pass::PassConfig {
                trigger: 0xC_02C1,
                idle_pc: 0x12_0002,
                max_steps: 100,
                irq: None,
            },
            msgs: Vec::new(),
            msg_base: 0,
            ping_pong: None,
            fx: None,
            isr: None,
            engine: Engine::Interp,
        };
        let fx_node = CoreNode::new(
            fx_job,
            Some((fx_cfg.input_base, FX_FRAMES)),
            OutTap::of_fx(&fx_cfg),
            FX_EVERY,
        );
        let names = vec!["sy".to_string(), "fx1".to_string()];
        let mut bus = build_bus(
            &names,
            vec![Box::new(sy_node), Box::new(fx_node)],
            &["sy>fx1".to_string()],
        )
        .unwrap();

        // Bad node names / non-SY source fail cleanly.
        assert!(enable_sy_layer_routes(&mut bus, &names, "missing", "fx1").is_err());
        assert!(enable_sy_layer_routes(&mut bus, &names, "fx1", "fx1").is_err());

        // Opt-in routes SY layer B (words 2..3) to fx1 +0x08 and layer C (words 4..5) to +0x10.
        enable_sy_layer_routes(&mut bus, &names, "sy", "fx1").unwrap();
        bus.run(3).unwrap();
        let fx = bus.nodes_mut()[1].core_mut().unwrap();
        assert_eq!(fx.dm_read(fx_cfg.input_base + 0x08), Ok(0.25f32.to_bits()));
        assert_eq!(
            fx.dm_read(fx_cfg.input_base + 0x09),
            Ok((-0.25f32).to_bits())
        );
        assert_eq!(fx.dm_read(fx_cfg.input_base + 0x10), Ok(0.5f32.to_bits()));
        assert_eq!(
            fx.dm_read(fx_cfg.input_base + 0x11),
            Ok((-0.5f32).to_bits())
        );
    }
}
