//! Opt-in routing of the tone chips into the FX cores as the firmware's own SPORT DMA descriptors
//! lay it out (D482, `lle_engine_run --fx-routing firmware`, `docs/research/lle-fx-routing.md`).
//! Default off: the engine keeps `load::default_routes` and its digests.
//!
//! Per FX pass, each tone chip's newest transmit half is copied word for word into its receive
//! block (even wire words to FX core 1, odd to FX core 2, as the receive descriptors say), and
//! FX core 2's output goes to the FX core 1 strip words it addresses. The host is FX core 1 alone.
//! The SY frame goes to the three synth cores before their passes ([`sy`], D1106), and the SMP's
//! transmit units into both FX cores ([`smp`]). Opt-in on top ([`Plan::sy_pitch`]): the voice
//! cores' pitch words go to the SY ([`sy_pitch`]).
//!
//! * VERIFIED (descriptors of the images): buffer addresses, word order, the split over the two FX
//!   cores. VERIFIED (`oq36-pno-fx-transfer.md`): PNO core 1 writes into PNO core 2's buffers
//!   through the `0x0A2xxxxx` window, delivered here right after the PNO core 1 pass.
//! * ASSUMED: the pairing of transmitter and receive block ([`plan::SOURCES`]); the timing (the
//!   transmit half that last changed, copied before the FX pass, so a tone chip that ran twice
//!   since keeps only its newer half); FX core 2's output reaching FX core 1 one pass later.

pub mod desc;
mod levels;
pub mod plan;
pub mod smp;
pub mod sy;
pub mod sy_pitch;

pub use levels::{report, Levels};

use crate::arm::ArmHost;
use crate::engine::LleEngine;
use crate::load::Images;
use levels::FX2_ROW;
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{BusNode, Dest, PassHook, Route};
use plan::{Link, RxHalf};
use smp::SmpFeed;
use std::path::Path;
use sy::SyFeed;
use sy_pitch::PitchFeed;

/// VERIFIED (`docs/research/lle-fx-stage-install.md` round 41): FX cores keep the strip base of the
/// pass in `DM(0xC02C5)`.
const STRIP_PTR: u32 = 0xC_02C5;
/// VERIFIED (`nord_sharc::runner::fx_run::FX2`): FX core 2 keeps its output pointer here.
const FX2_OUT_PTR: u32 = 0xC_03D7;
/// Words of one FX core 2 output block: 4 stereo frames (`fx_run::FX2`).
const FX2_OUT_WORDS: u32 = 8;
/// VERIFIED (`docs/research/lle-fx-stage-install.md` round 24): an FX strip half is 260 words.
const STRIP_WORDS: u32 = 0x104;
/// VERIFIED (`nord_sharc::core::periph::sport` and its tests): global word address of `DM(0)` of core 1.
const CORE1_GLOBAL: u32 = 0x0A00_0000;
/// The other core's `DM` window (`nord_sharc::core::window`).
const WINDOW: std::ops::Range<u32> = 0x0A20_0000..0x0A30_0000;

/// The descriptor plan of an image directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Tone chip strips into the FX cores.
    pub links: Vec<Link>,
    /// The synth cores' rings for the SY frame.
    pub sy: Vec<sy::Ring>,
    /// The FX receive slots of the SMP units.
    pub smp: smp::Slots,
    /// Opt-in: the synth voice cores write the SY pitch table ([`sy_pitch`]) and the SY runs one
    /// interrupt per pass. Off in [`read_plan`].
    pub sy_pitch: bool,
}

/// Reads the plan from the L2 images under `dir`.
pub fn read_plan(dir: &Path) -> Result<Plan, String> {
    let l2 = |chip: &str| {
        let p = dir.join(chip).join("core1_l2.bin");
        std::fs::read(&p)
            .map(|b| desc::parse(&b))
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let (pno, org, fx) = (l2("PNO")?, l2("ORG")?, l2("FX")?);
    let tone = |d: &str| if d == "ORG" { org.clone() } else { pno.clone() };
    Ok(Plan {
        links: plan::links(&tone, &fx)?,
        sy: sy::rx_rings(&tone)?,
        smp: smp::rx_slots(&fx)?,
        sy_pitch: false,
    })
}

/// The host routes of this wiring: FX core 1 to the host. The other sources reach the FX cores,
/// and the SY frame the synth cores, through the hook, not through the bus.
pub fn routes(names: &[String]) -> Result<Vec<Route>, String> {
    let fx1 = names
        .iter()
        .position(|x| x == "fx1")
        .ok_or("--fx-routing firmware needs FX core 1")?;
    Ok(vec![Route {
        from: fx1,
        to: Dest::Host,
        gain: 1.0,
    }])
}

struct Wire {
    node: usize,
    row: usize,
    link: Link,
    seen: [Vec<u32>; 2],
    newest: usize,
}

struct Hook {
    wires: Vec<Wire>,
    /// `None` without an SY chip.
    sy: Option<SyFeed>,
    /// `None` without an SMP chip.
    smp: Option<SmpFeed>,
    /// `(PNO core 1, PNO core 2)` of the window writes.
    alias: Option<(usize, usize)>,
    fx: [Option<usize>; 2],
    levels: Levels,
    pitch: Option<PitchFeed>,
}

fn core(nodes: &mut [Box<dyn BusNode>], i: usize) -> Option<&mut Core> {
    nodes[i].core_mut()
}

fn read(c: &mut Core, words: &[u32]) -> Vec<u32> {
    words.iter().map(|&w| c.dm_read(w).unwrap_or(0)).collect()
}

/// The strip base of the pass of an FX core: its pointer word when it names one of the two halves,
/// else the first half.
fn half_of<'a>(c: &mut Core, rx: &'a [RxHalf; 2], block0: &[u32; 2]) -> &'a RxHalf {
    let base = c.dm_read(STRIP_PTR).unwrap_or(0);
    &rx[usize::from(base == block0[1])]
}

impl PassHook for Hook {
    fn before(&mut self, node: usize, nodes: &mut [Box<dyn BusNode>]) {
        if let Some(sy) = &self.sy {
            sy.feed(node, nodes, &self.levels);
        }
        if let Some(pitch) = self.pitch.as_ref().filter(|p| p.sy == node) {
            pitch.deliver(nodes);
        }
        let (Some(fx1), fx2) = (self.fx[0], self.fx[1]) else {
            return;
        };
        if node != fx1 || self.wires.is_empty() {
            return;
        }
        let block0 = self.strip_bases();
        if let Some(smp) = &mut self.smp {
            let Some(c1) = core(nodes, fx1) else { return };
            let half = usize::from(c1.dm_read(STRIP_PTR) == Ok(block0[1]));
            smp.deliver(half, self.fx, nodes, &self.levels);
        }
        for w in &self.wires {
            let words = w.seen[w.newest].clone();
            let Some(c1) = core(nodes, fx1) else { return };
            let rx = half_of(c1, &w.link.rx, &block0).words.clone();
            for (&(k, dm), &v) in rx.iter().zip(&words) {
                let Some(n) = [Some(fx1), fx2][k] else {
                    continue;
                };
                if let Some(c) = core(nodes, n) {
                    let _ = c.dm_write(dm, v);
                    self.levels.note(w.row, k, v);
                }
            }
        }
    }

    fn after(&mut self, node: usize, nodes: &mut [Box<dyn BusNode>]) {
        if let Some((from, to)) = self.alias {
            if node == from {
                let writes = core(nodes, from).map(Core::take_window_writes);
                if let (Some(writes), Some(c)) = (writes, core(nodes, to)) {
                    for (a, v) in writes {
                        let _ = c.dm_write(a - WINDOW.start, v);
                    }
                }
            }
        }
        if let Some(smp) = &mut self.smp {
            if smp.smp == node {
                smp.collect(nodes);
            }
        }
        for w in &mut self.wires {
            if w.node != node {
                continue;
            }
            let Some(c) = core(nodes, node) else { continue };
            for h in 0..2 {
                let now = read(c, &w.link.tx[h]);
                if now != w.seen[h] {
                    w.seen[h] = now;
                    w.newest = h;
                }
            }
        }
        if self.fx[1] == Some(node) {
            self.return_fx2(nodes);
        }
    }
}

impl Hook {
    /// The two strip bases (ring halves of receive block 0).
    fn strip_bases(&self) -> [u32; 2] {
        self.wires
            .iter()
            .find(|w| w.link.block == 0)
            .map_or([0, 0], |w| [w.link.rx[0].base, w.link.rx[1].base])
    }

    /// FX core 2's output block, at the address it points to in FX core 1's memory, moved to the
    /// same strip offset of the half FX core 1 reads.
    fn return_fx2(&mut self, nodes: &mut [Box<dyn BusNode>]) {
        let [Some(fx1), Some(fx2)] = self.fx else {
            return;
        };
        let bases = self.strip_bases();
        let Some(c2) = core(nodes, fx2) else { return };
        let ptr = c2.dm_read(FX2_OUT_PTR).unwrap_or(0);
        let out: Vec<u32> = (0..FX2_OUT_WORDS)
            .map(|k| c2.dm_read(ptr.wrapping_add(k)).unwrap_or(0))
            .collect();
        let dm = ptr.wrapping_sub(CORE1_GLOBAL);
        // the half the pointer lies in: the nearest strip base below it
        let Some(base) = bases.iter().filter(|&&b| b <= dm).max() else {
            return;
        };
        let off = dm - base;
        // a pointer that is not inside the strip is not copied anywhere
        if off > STRIP_WORDS - FX2_OUT_WORDS {
            return;
        }
        let Some(c1) = core(nodes, fx1) else { return };
        let read_base = if c1.dm_read(STRIP_PTR) == Ok(bases[1]) {
            bases[1]
        } else {
            bases[0]
        };
        for (k, v) in out.into_iter().enumerate() {
            let _ = c1.dm_write(read_base + off + k as u32, v);
            self.levels.note(FX2_ROW, 0, v);
        }
    }
}

impl<A: ArmHost> LleEngine<A> {
    /// Turns the firmware wiring on. The engine must have been built with [`routes`]. Refused next
    /// to the core aliases or strip transmits, which model parts of the same path.
    pub fn set_fw_routing(&mut self, plan: Plan) -> Result<Levels, String> {
        if !self.core_alias.is_empty() || !self.strip_tx.is_empty() {
            return Err("the firmware routing cannot be combined with core aliases".into());
        }
        let names = self.node_names().to_vec();
        let at = |n: &str| names.iter().position(|x| x == n);
        let fx = [at("fx1"), at("fx2")];
        if fx[0].is_none() {
            return Err("the firmware routing needs FX core 1".into());
        }
        let sy = match at("sy") {
            None => None,
            Some(n) => {
                let c = self.bus.nodes_mut()[n]
                    .core_mut()
                    .ok_or("the firmware routing needs the SY core")?;
                sy::check_tx(c)?;
                let rings = plan
                    .sy
                    .into_iter()
                    .filter_map(|r| Some((at(r.dest)?, r)))
                    .collect();
                Some(SyFeed { sy: n, rings })
            }
        };
        let pitch = if plan.sy_pitch {
            let sy = at("sy").ok_or("the SY pitch link needs the SY chip")?;
            let c = self.bus.nodes_mut()[sy]
                .core_mut()
                .ok_or("the SY pitch link needs the SY core")?;
            sy_pitch::check_rx(c)?;
            let sources = sy_pitch::SOURCES
                .iter()
                .map(|&(name, first, count)| {
                    let node = at(name)
                        .ok_or_else(|| format!("the SY pitch link needs the {name} chip"))?;
                    Ok((node, first, count))
                })
                .collect::<Result<_, String>>()?;
            // each interrupt renders two frames, so a pass of two frames takes one
            if !self.bus.nodes_mut()[sy].set_isrs_per_pass(1) {
                return Err("the SY pitch link needs an SY node with an interrupt count".into());
            }
            Some(PitchFeed { sy, sources })
        } else {
            None
        };
        let smp = match at("smp") {
            None => None,
            Some(n) => {
                if !self.bus.nodes_mut()[n].set_unit_port(true) {
                    return Err("the firmware routing needs the SMP transmit units".into());
                }
                Some(SmpFeed {
                    smp: n,
                    slots: plan.smp,
                    pending: Vec::new(),
                })
            }
        };
        let wires = plan
            .links
            .into_iter()
            .map(|link| {
                let node = at(link.source).ok_or_else(|| {
                    format!("the firmware routing needs the {} chip", link.source)
                })?;
                Ok(Wire {
                    node,
                    row: link.block.min(2),
                    seen: [vec![0; link.tx[0].len()], vec![0; link.tx[1].len()]],
                    newest: 0,
                    link,
                })
            })
            .collect::<Result<_, String>>()?;
        for n in fx.into_iter().flatten() {
            if !self.bus.nodes_mut()[n].detach_input() {
                return Err(format!("{}: cannot take its input from memory", names[n]));
            }
        }
        let alias = at("pno1").zip(at("pno2"));
        if let Some((from, _)) = alias {
            if let Some(c) = self.bus.nodes_mut()[from].core_mut() {
                c.set_window_log(Some(WINDOW));
            }
        }
        let levels = Levels::default();
        self.bus.set_pass_hook(Some(Box::new(Hook {
            wires,
            sy,
            pitch,
            smp,
            alias,
            fx,
            levels: levels.clone(),
        })));
        Ok(levels)
    }
}

/// Loads the plan for `images` read from `dir`; an error names the missing piece.
pub fn plan_for(dir: &Path, images: &Images) -> Result<Plan, String> {
    if images.chips.is_empty() {
        return Err("--fx-routing firmware needs the DSP images".into());
    }
    read_plan(dir)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod strip_tests {
    use super::*;

    #[test]
    fn the_strip_pointer_picks_the_receive_half() {
        let half = |base| RxHalf {
            base,
            words: Vec::new(),
        };
        let rx = [half(0x40), half(0x240)];
        let mut c = Core::new(&[]);
        for (pointer, want) in [(0, 0x40), (0x40, 0x40), (0x240, 0x240)] {
            c.dm_write(STRIP_PTR, pointer).unwrap();
            assert_eq!(half_of(&mut c, &rx, &[0x40, 0x240]).base, want);
        }
    }
}
