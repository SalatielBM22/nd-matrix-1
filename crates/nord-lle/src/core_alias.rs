//! Opt-in model of the `0x28xxxxxx` core aliases: one core's writes into the other core's data
//! window reach the other chip's data memory (`NS4_LLE_CORE_ALIAS`, default off).
//!
//! Each chip of the engine owns a private memory, so the window at word address `0x0A200000 + w`
//! (= the other core's `DM(w)`, see `nord-sharc/src/core/window.rs`) would stay in the writer's
//! sparse store. With a link `from:to` set, the writes of `from` into the window are logged and,
//! after every ARM tick, written into `DM(addr - base)` of `to`. One direction per link; give
//! `pno1:pno2,pno2:pno1` for both. Timing is per tick, not per pass (ASSUMED coarse: the lane
//! records are read by the other core one pass later at the earliest on hardware).
//! Reads are not mirrored by default: a core reading the window sees what it wrote itself.
//!
//! Opt-in refinements (`NS4_LLE_CORE_ALIAS_OPTS=reads,pass`, D373, on top of the link):
//! * `reads`: the window addresses `from` reads are logged; their values are refreshed from
//!   `to`'s `DM(addr - base)` before each pass of `from` and after each pass of `to`. The first
//!   read of an address still returns the old value (the address is only known once read).
//! * `pass`: window writes are delivered right after the writer's pass (a later chip of the same
//!   tick sees them in that tick) instead of after the whole tick.
use crate::arm::ArmHost;
use crate::engine::LleEngine;
use nord_sharc::runner::audio_bus::{BusNode, PassHook};

/// Opt-in refinements of the links.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opts {
    /// Mirror reads of the window ([`Opts`] docs above).
    pub reads: bool,
    /// Deliver writes per pass, not per tick.
    pub per_pass: bool,
}

/// Parses `reads`, `pass` (comma separated, either order, empty = defaults).
pub fn parse_opts(spec: &str) -> Result<Opts, String> {
    let mut o = Opts::default();
    for w in spec.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        match w {
            "reads" => o.reads = true,
            "pass" => o.per_pass = true,
            _ => {
                return Err(format!(
                    "NS4_LLE_CORE_ALIAS_OPTS {w:?}: want reads and/or pass"
                ))
            }
        }
    }
    Ok(o)
}

type Links = Vec<(usize, usize, u32)>;

/// Moves the logged window writes of `from` into `to`.
fn deliver(nodes: &mut [Box<dyn BusNode>], from: usize, to: usize, base: u32) {
    let writes = match nodes[from].core_mut() {
        Some(c) => c.take_window_writes(),
        None => return,
    };
    if let Some(c) = nodes[to].core_mut() {
        for (a, v) in writes {
            let _ = c.dm_write(a - base, v);
        }
    }
}

/// Refreshes the window words `from` has read with the current `DM` of `to`.
fn refresh_reads(nodes: &mut [Box<dyn BusNode>], from: usize, to: usize, base: u32) {
    let addrs = match nodes[from].core_mut() {
        Some(c) => c.window_read_addrs(),
        None => return,
    };
    let vals: Vec<(u32, u32)> = match nodes[to].core_mut() {
        Some(c) => addrs
            .into_iter()
            .map(|a| (a, c.dm_read(a - base).unwrap_or(0)))
            .collect(),
        None => return,
    };
    if let Some(c) = nodes[from].core_mut() {
        for (a, v) in vals {
            c.set_window_word(a, v);
        }
    }
}

/// Per-pass delivery and read refresh (installed with [`Opts::per_pass`] or [`Opts::reads`]).
struct AliasHook {
    links: Links,
    opts: Opts,
}

impl PassHook for AliasHook {
    fn before(&mut self, i: usize, nodes: &mut [Box<dyn BusNode>]) {
        if self.opts.reads {
            for &(from, to, base) in self.links.iter().filter(|l| l.0 == i) {
                refresh_reads(nodes, from, to, base);
            }
        }
    }

    fn after(&mut self, i: usize, nodes: &mut [Box<dyn BusNode>]) {
        for &(from, to, base) in &self.links {
            if from == i && self.opts.per_pass {
                deliver(nodes, from, to, base);
            }
            if to == i && self.opts.reads {
                refresh_reads(nodes, from, to, base);
            }
        }
    }
}

/// Word address of the other core's `DM(0)` in the global map (byte `0x28800000`).
/// ASSUMED: same base for all pairs; VERIFIED only for PNO core 1 to core 2 (round 42, 43).
pub const DEFAULT_BASE: u32 = 0x0A20_0000;
/// Words of one core's L1 window (4 MiB of bytes = 1 Mi words).
pub const WINDOW_WORDS: u32 = 0x10_0000;

/// One forwarding link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub base: u32,
}

/// Parses `from:to[:BASEHEX],...`.
pub fn parse(spec: &str) -> Result<Vec<Link>, String> {
    spec.split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|item| {
            let p: Vec<&str> = item.trim().split(':').collect();
            let base = match p.len() {
                2 => DEFAULT_BASE,
                3 => u32::from_str_radix(p[2].trim_start_matches("0x"), 16)
                    .map_err(|e| format!("NS4_LLE_CORE_ALIAS {item:?}: bad base: {e}"))?,
                _ => return Err(format!("NS4_LLE_CORE_ALIAS {item:?}: want from:to[:BASE]")),
            };
            Ok(Link {
                from: p[0].into(),
                to: p[1].into(),
                base,
            })
        })
        .collect()
}

impl<A: ArmHost> LleEngine<A> {
    /// Turns the links on (replacing earlier ones); fails on an unknown chip name.
    pub fn set_core_alias(&mut self, links: &[Link]) -> Result<(), String> {
        self.set_core_alias_opts(links, Opts::default())
    }

    /// [`Self::set_core_alias`] with the opt-in refinements.
    pub fn set_core_alias_opts(&mut self, links: &[Link], opts: Opts) -> Result<(), String> {
        let mut at = Vec::new();
        for l in links {
            let find = |n: &str| {
                self.node_names()
                    .iter()
                    .position(|x| x == n)
                    .ok_or_else(|| format!("NS4_LLE_CORE_ALIAS: no chip {n:?}"))
            };
            at.push((find(&l.from)?, find(&l.to)?, l.base));
        }
        for &(from, _, base) in &at {
            if let Some(c) = self.bus.nodes_mut()[from].core_mut() {
                c.set_window_log(Some(base..base + WINDOW_WORDS));
                c.set_window_read_log(opts.reads);
            }
        }
        let hook = (opts.reads || opts.per_pass).then(|| {
            Box::new(AliasHook {
                links: at.clone(),
                opts,
            }) as Box<dyn PassHook>
        });
        self.bus.set_pass_hook(hook);
        self.core_alias_reads = opts.reads;
        self.core_alias = at;
        Ok(())
    }

    /// Moves the logged window writes of every link into the other chip (after each tick).
    pub(crate) fn forward_core_alias(&mut self) {
        for i in 0..self.core_alias.len() {
            let (from, to, base) = self.core_alias[i];
            deliver(self.bus.nodes_mut(), from, to, base);
            if self.core_alias_reads {
                refresh_reads(self.bus.nodes_mut(), from, to, base);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::arm::FakeArm;

    #[test]
    fn links_parse_with_default_and_explicit_base_and_bad_ones_fail() {
        let l = parse("pno1:pno2, org1:org2:0a400000").unwrap();
        assert_eq!(l[0].base, DEFAULT_BASE);
        assert_eq!((l[1].from.as_str(), l[1].base), ("org1", 0x0A40_0000));
        assert!(parse("pno1").is_err() && parse("a:b:zz").is_err());
        assert!(parse("").unwrap().is_empty());
    }

    /// Two idle real cores `a` and `b` (the program of the `engine_core_tests` helper).
    pub(crate) fn two_chips() -> LleEngine<FakeArm> {
        use crate::engine::{ChipNode, Precision};
        use nord_sharc::core::Core;
        use nord_sharc::runner::audio_bus::{Dest, Route};
        use nord_sharc::runner::audio_bus_node::{CoreNode, OutTap};
        use nord_sharc::runner::pass::PassConfig;
        use nord_sharc::runner::pass_sched::{Engine, PassJob};
        let chip = |name: &str, core_no: u8| {
            let mut data = vec![0u8; 0x24_0000];
            for p in [0x9004u16, 0x0000, 0x06be, 0x0012, 0x0000] {
                data.extend_from_slice(&p.to_le_bytes());
            }
            let mut core = Core::new(&data);
            core.pc = 0x12_0000;
            core.i[0] = 0xB_00E2;
            let job = PassJob {
                name: name.into(),
                core,
                cfg: PassConfig {
                    trigger: 0xB_00E2,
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
            ChipNode {
                comm: 1,
                core: core_no,
                name: name.into(),
                node: Box::new(CoreNode::new(
                    job,
                    None,
                    OutTap::Lane { set: 2, pair: 0 },
                    1,
                )),
            }
        };
        let routes = vec![Route {
            from: 0,
            to: Dest::Host,
            gain: 1.0,
        }];
        LleEngine::new(
            FakeArm::default(),
            vec![chip("a", 1), chip("b", 2)],
            routes,
            Precision::Exact,
        )
        .unwrap()
    }

    #[test]
    fn opts_parse_and_reject_unknown_words() {
        assert_eq!(parse_opts("").unwrap(), Opts::default());
        let o = parse_opts("pass, reads").unwrap();
        assert!(o.reads && o.per_pass);
        assert!(parse_opts("reads,fast").is_err());
    }

    /// The window word `0x0A2C00C8` of chip `a` is `DM(0xC00C8)` of chip `b`.
    #[test]
    fn a_window_read_sees_the_other_chip_only_with_the_reads_option() {
        for reads in [false, true] {
            let mut e = two_chips();
            let opts = Opts {
                reads,
                per_pass: false,
            };
            e.set_core_alias_opts(&parse("a:b").unwrap(), opts).unwrap();
            let _ = e.bus.nodes_mut()[1]
                .core_mut()
                .unwrap()
                .dm_write(0xC_00C8, 0x55);
            let a = |e: &mut LleEngine<FakeArm>| {
                e.bus.nodes_mut()[0]
                    .core_mut()
                    .unwrap()
                    .dm_read(0x0A2C_00C8)
            };
            assert_eq!(a(&mut e), Ok(0), "the first read registers the address");
            e.step().unwrap();
            assert_eq!(a(&mut e), Ok(if reads { 0x55 } else { 0 }));
            let _ = e.bus.nodes_mut()[1]
                .core_mut()
                .unwrap()
                .dm_write(0xC_00C8, 0x66);
            e.step().unwrap();
            assert_eq!(a(&mut e), Ok(if reads { 0x66 } else { 0 }));
        }
    }

    /// Per-pass timing: the writer's pass hands its window writes over before the next chip runs.
    #[test]
    fn per_pass_delivery_happens_at_the_writers_pass_not_at_the_end_of_the_tick() {
        let mut e = two_chips();
        let opts = Opts {
            reads: false,
            per_pass: true,
        };
        e.set_core_alias_opts(&parse("a:b").unwrap(), opts).unwrap();
        let _ = e.bus.nodes_mut()[0]
            .core_mut()
            .unwrap()
            .dm_write(0x0A2C_00C8, 9);
        // run only the bus (no `forward_core_alias`): the hook alone must deliver
        e.bus.run_tick().unwrap();
        let b = e.bus.nodes_mut()[1].core_mut().unwrap();
        assert_eq!(b.dm_read(0xC_00C8), Ok(9));
        // without the option the same write stays in the log until the engine forwards it
        let mut e = two_chips();
        e.set_core_alias(&parse("a:b").unwrap()).unwrap();
        let _ = e.bus.nodes_mut()[0]
            .core_mut()
            .unwrap()
            .dm_write(0x0A2C_00C8, 9);
        e.bus.run_tick().unwrap();
        assert_eq!(
            e.bus.nodes_mut()[1].core_mut().unwrap().dm_read(0xC_00C8),
            Ok(0)
        );
    }

    #[test]
    fn a_window_write_reaches_the_other_chip_only_when_the_link_is_set() {
        for on in [false, true] {
            let mut e = two_chips();
            if on {
                e.set_core_alias(&parse("a:b").unwrap()).unwrap();
            }
            let a = e.bus.nodes_mut()[0].core_mut().unwrap();
            let _ = a.dm_write(0x0A2C_00C8, 0x1234);
            e.step().unwrap();
            let b = e.bus.nodes_mut()[1].core_mut().unwrap();
            assert_eq!(b.dm_read(0xC_00C8), Ok(if on { 0x1234 } else { 0 }));
        }
        assert!(two_chips().set_core_alias(&parse("a:zz").unwrap()).is_err());
    }
}
