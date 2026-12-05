//! Opt-in model of the `0x28xxxxxx` core aliases: one core's writes into the other core's data
//! window reach the other chip's data memory (`NS4_LLE_CORE_ALIAS`, default off).
//!
//! Each chip of the engine owns a private memory, so the window at word address `0x0A200000 + w`
//! (= the other core's `DM(w)`, see `nord-sharc/src/core/window.rs`) would stay in the writer's
//! sparse store. With a link `from:to` set, the writes of `from` into the window are logged and,
//! after every ARM tick, written into `DM(addr - base)` of `to`. One direction per link; give
//! `pno1:pno2,pno2:pno1` for both. Timing is per tick, not per pass (ASSUMED coarse: the lane
//! records are read by the other core one pass later at the earliest on hardware).
//! Reads are not mirrored: a core reading the window sees what it wrote itself.
use crate::arm::ArmHost;
use crate::engine::LleEngine;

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
            }
        }
        self.core_alias = at;
        Ok(())
    }

    /// Moves the logged window writes of every link into the other chip (after each tick).
    pub(crate) fn forward_core_alias(&mut self) {
        for i in 0..self.core_alias.len() {
            let (from, to, base) = self.core_alias[i];
            let writes = match self.bus.nodes_mut()[from].core_mut() {
                Some(c) => c.take_window_writes(),
                None => continue,
            };
            if let Some(c) = self.bus.nodes_mut()[to].core_mut() {
                for (a, v) in writes {
                    let _ = c.dm_write(a - base, v);
                }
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
