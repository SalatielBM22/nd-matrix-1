//! Opt-in routing of the tone chips into the FX cores as the firmware's own SPORT DMA descriptors
//! lay it out (D482, `lle_engine_run --fx-routing firmware`, `docs/research/lle-fx-routing.md`).
//! Default off: the engine keeps `load::default_routes` and its digests.
//!
//! Per FX pass, each tone chip's newest transmit half is copied word for word into its receive
//! block (even wire words to FX core 1, odd to FX core 2, as the receive descriptors say), and
//! FX core 2's output goes to the FX core 1 strip words it addresses. The host is FX core 1 alone.
//!
//! * VERIFIED (descriptors of the images): buffer addresses, word order, the split over the two FX
//!   cores. VERIFIED (`oq36-pno-fx-transfer.md`): PNO core 1 writes into PNO core 2's buffers
//!   through the `0x0A2xxxxx` window, delivered here right after the PNO core 1 pass.
//! * ASSUMED: the pairing of transmitter and receive block ([`plan::SOURCES`]); the timing (the
//!   transmit half that last changed, copied before the FX pass, so a tone chip that ran twice
//!   since keeps only its newer half); FX core 2's output reaching FX core 1 one pass later.

pub mod desc;
pub mod plan;

use crate::arm::ArmHost;
use crate::engine::LleEngine;
use crate::load::Images;
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{BusNode, Dest, PassHook, Route};
use nord_sharc::runner::audio_bus_node::SMP_FX_PORT;
use plan::{Link, RxHalf};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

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
pub fn read_plan(dir: &Path) -> Result<Vec<Link>, String> {
    let l2 = |chip: &str| {
        let p = dir.join(chip).join("core1_l2.bin");
        std::fs::read(&p)
            .map(|b| desc::parse(&b))
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let (pno, org, fx) = (l2("PNO")?, l2("ORG")?, l2("FX")?);
    plan::links(&|d| if d == "ORG" { org.clone() } else { pno.clone() }, &fx)
}

/// The host routes of this wiring: FX core 1 to the host, and the SMP serial frames into its own
/// FX core 1 receive words as before (`load::default_routes`, ASSUMED). The other sources reach the
/// FX cores through the hook, not through the bus, and SY has no known receiver.
pub fn routes(names: &[String]) -> Result<Vec<Route>, String> {
    let at = |n: &str| names.iter().position(|x| x == n);
    let fx1 = at("fx1").ok_or("--fx-routing firmware needs FX core 1")?;
    let mut r = vec![Route {
        from: fx1,
        to: Dest::Host,
        gain: 1.0,
    }];
    if let Some(smp) = at("smp") {
        r.push(Route {
            from: smp,
            to: Dest::NodePort {
                node: fx1,
                port: SMP_FX_PORT,
            },
            gain: 1.0,
        });
    }
    Ok(r)
}

/// Peak magnitude of the words delivered, per link and FX core, then FX core 2 to core 1.
#[derive(Clone, Default)]
pub struct Levels(Arc<[[AtomicU32; 2]; 4]>);

impl Levels {
    fn note(&self, row: usize, core: usize, word: u32) {
        let x = f32::from_bits(word).abs();
        if x.is_finite() {
            // the bit patterns of non-negative floats order like the values
            self.0[row][core].fetch_max(x.to_bits(), Relaxed);
        }
    }

    pub fn peak(&self, row: usize, core: usize) -> f32 {
        f32::from_bits(self.0[row][core].load(Relaxed))
    }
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
    /// `(PNO core 1, PNO core 2)` of the window writes.
    alias: Option<(usize, usize)>,
    fx: [Option<usize>; 2],
    levels: Levels,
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
        let (Some(fx1), fx2) = (self.fx[0], self.fx[1]) else {
            return;
        };
        if node != fx1 || self.wires.is_empty() {
            return;
        }
        let block0 = self.strip_bases();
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
            self.levels.note(3, 0, v);
        }
    }
}

impl<A: ArmHost> LleEngine<A> {
    /// Turns the firmware wiring on. The engine must have been built with [`routes`]. Refused next
    /// to the core aliases or strip transmits, which model parts of the same path.
    pub fn set_fw_routing(&mut self, plan: Vec<Link>) -> Result<Levels, String> {
        if !self.core_alias.is_empty() || !self.strip_tx.is_empty() {
            return Err("the firmware routing cannot be combined with core aliases".into());
        }
        let names = self.node_names().to_vec();
        let at = |n: &str| names.iter().position(|x| x == n);
        let fx = [at("fx1"), at("fx2")];
        if fx[0].is_none() {
            return Err("the firmware routing needs FX core 1".into());
        }
        let wires = plan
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
            alias,
            fx,
            levels: levels.clone(),
        })));
        Ok(levels)
    }
}

/// Lines naming what arrived where, for the run report.
pub fn report(levels: &Levels) -> String {
    let mut s = String::from("firmware routing, peak |word| delivered (fx1 / fx2):\n");
    for (row, (source, ..)) in plan::SOURCES.iter().enumerate() {
        s.push_str(&format!(
            "  {source:<5} block {row}  {:.6} / {:.6}\n",
            levels.peak(row, 0),
            levels.peak(row, 1)
        ));
    }
    s.push_str(&format!("  fx2 -> fx1 strip   {:.6}\n", levels.peak(3, 0)));
    s
}

/// Loads the plan for `images` read from `dir`; an error names the missing piece.
pub fn plan_for(dir: &Path, images: &Images) -> Result<Vec<Link>, String> {
    if images.chips.is_empty() {
        return Err("--fx-routing firmware needs the DSP images".into());
    }
    read_plan(dir)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod report_tests {
    use super::*;

    #[test]
    fn the_report_names_every_source_and_keeps_the_peak_magnitude() {
        let levels = Levels::default();
        for x in [0.25f32, -0.5, f32::NAN] {
            levels.note(2, 1, x.to_bits());
        }
        assert_eq!(levels.peak(2, 1), 0.5);
        assert_eq!(levels.peak(2, 0), 0.0);
        let text = report(&levels);
        for (source, ..) in plan::SOURCES {
            assert!(text.contains(source), "{source}");
        }
        assert!(text.contains("0.500000") && text.contains("fx2 -> fx1"));
    }
}
