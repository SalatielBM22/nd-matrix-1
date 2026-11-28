//! Provenance: every coefficient, seed and increment below is ASSUMED. They are arbitrary test
//! values, chosen only so the arithmetic is stateful and order sensitive (a changed sum order, a
//! frame one tick early or late, or a repeated frame changes the output bits). Nothing is compared
//! with hardware or firmware; nothing here would be confirmed by anything but the equivalence
//! tests themselves.
//!
//! Synthetic nodes for the threaded-bus tests: stateful, order-sensitive stand-ins for the ORG/PNO
//! producers, the SY/SMP sources and the FX consumers, plus a wrapper that injects timing jitter
//! and faults. No firmware, no `Core`: the state is plain `f32` arithmetic whose result changes if
//! a frame is summed in another order, arrives one tick early or late, or is consumed twice.
use crate::runner::audio_bus::{AudioBus, BusNode, Dest, Frame, Route};
use std::time::Duration;

/// Tone producer (ORG/PNO/SY/SMP stand-in): a detuned saw with LCG noise through a one-pole
/// low-pass, `frames` frames per pass.
pub struct Tone {
    pub phase: f32,
    pub inc: f32,
    pub lp: [f32; 2],
    pub seed: u32,
    pub frames: usize,
    pub every: u32,
}

impl Tone {
    pub fn new(inc: f32, frames: usize, every: u32, seed: u32) -> Self {
        Self {
            phase: 0.0,
            inc,
            lp: [0.0; 2],
            seed,
            frames,
            every,
        }
    }
}

impl BusNode for Tone {
    fn in_frames(&self) -> usize {
        0
    }
    fn every(&self) -> u32 {
        self.every
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok((0..self.frames)
            .map(|_| {
                self.phase += self.inc;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                self.seed = self
                    .seed
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let noise = (self.seed >> 8) as f32 / 8_388_608.0 - 1.0;
                let x = self.phase * 2.0 - 1.0 + 0.01 * noise;
                self.lp[0] += 0.2 * (x - self.lp[0]);
                self.lp[1] += 0.15 * (-x - self.lp[1]);
                self.lp
            })
            .collect())
    }
}

/// FX consumer stand-in: `frames` in and out per pass through a feedback delay with a
/// non-linearity, so the output depends on every earlier input frame in order.
pub struct Echo {
    pub line: [Frame; 8],
    pub at: usize,
    pub frames: usize,
    pub every: u32,
}

impl Echo {
    pub fn new(frames: usize, every: u32) -> Self {
        Self {
            line: [[0.0; 2]; 8],
            at: 0,
            frames,
            every,
        }
    }
}

impl BusNode for Echo {
    fn in_frames(&self) -> usize {
        self.frames
    }
    fn every(&self) -> u32 {
        self.every
    }
    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(input
            .iter()
            .map(|x| {
                let d = self.line[self.at];
                let y = [x[0] + 0.35 * d[0], x[1] + 0.35 * d[1]];
                let y = [y[0] / (1.0 + y[0].abs()), y[1] / (1.0 + y[1].abs())];
                self.line[self.at] = [0.6 * y[0] + 0.1 * x[0], 0.6 * y[1] + 0.1 * x[1]];
                self.at = (self.at + 1) % self.line.len();
                y
            })
            .collect())
    }
}

/// A fault a [`Jitter`] node raises at its `pass`-th pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    Error(u32),
    Panic(u32),
}

/// Wraps a node: sleeps or yields a pseudo-random time before every pass (timing only) and raises
/// a [`Fault`] at a chosen pass.
pub struct Jitter {
    pub inner: Box<dyn BusNode + Send>,
    rng: u64,
    max_us: u64,
    pass: u32,
    fault: Option<Fault>,
}

impl Jitter {
    pub fn new(
        inner: Box<dyn BusNode + Send>,
        seed: u64,
        max_us: u64,
        fault: Option<Fault>,
    ) -> Self {
        Self {
            inner,
            rng: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            max_us,
            pass: 0,
            fault,
        }
    }

    fn next(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }
}

impl BusNode for Jitter {
    fn in_frames(&self) -> usize {
        self.inner.in_frames()
    }
    fn every(&self) -> u32 {
        self.inner.every()
    }
    fn post(&mut self, w1: u32, w2: u32) -> bool {
        self.inner.post(w1, w2)
    }
    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        let r = self.next();
        if self.max_us > 0 {
            match r % 4 {
                0 => std::thread::sleep(Duration::from_micros((r >> 8) % self.max_us)),
                1 => std::thread::yield_now(),
                _ => {}
            }
        }
        let p = self.pass;
        self.pass += 1;
        match self.fault {
            Some(Fault::Error(at)) if at == p => return Err(format!("boom at pass {p}")),
            Some(Fault::Panic(at)) if at == p => panic!("kaboom at pass {p}"),
            _ => {}
        }
        self.inner.run_pass(input)
    }
}

/// Faults per node index for [`graph`].
pub type Faults = [(usize, Fault)];

/// The test graph: ORG, PNO, SY tone sources every tick (2 frames), SMP every 2nd tick (4 frames),
/// FX1 and FX2 (4 frames in and out every 2nd tick), and a modulator MOD (2 frames every tick)
/// closing the loop FX1 > FX2 > MOD > FX1. Node order: 0 org, 1 pno, 2 sy, 3 smp, 4 fx1, 5 fx2,
/// 6 mod. Routes are interleaved on purpose (the float sums depend on route order); the host gets
/// FX2, FX1 and ORG (different lengths per tick). Every FIFO is balanced: what is routed into a
/// node per two ticks equals what it consumes.
pub fn graph(
    seed: u64,
    max_us: u64,
    faults: &Faults,
) -> (Vec<Box<dyn BusNode + Send>>, Vec<Route>) {
    let raw: Vec<Box<dyn BusNode + Send>> = vec![
        Box::new(Tone::new(0.013, 2, 1, 11)),
        Box::new(Tone::new(0.0071, 2, 1, 23)),
        Box::new(Tone::new(0.0213, 2, 1, 37)),
        Box::new(Tone::new(0.0319, 4, 2, 41)),
        Box::new(Echo::new(4, 2)),
        Box::new(Echo::new(4, 2)),
        Box::new(Echo::new(2, 1)),
    ];
    let nodes = raw
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            let fault = faults.iter().find(|(k, _)| *k == i).map(|(_, f)| *f);
            Box::new(Jitter::new(n, seed.wrapping_add(i as u64), max_us, fault))
                as Box<dyn BusNode + Send>
        })
        .collect();
    let r = |from, to, gain| Route { from, to, gain };
    let n = Dest::Node;
    let routes = vec![
        r(0, n(4), 1.0),
        r(3, n(5), 1.0),
        r(1, n(4), 0.5),
        r(4, n(5), 0.9),
        r(5, Dest::Host, 1.0),
        r(2, n(4), 0.25),
        r(5, n(6), 0.5),
        r(0, Dest::Host, 0.1),
        r(6, n(4), 0.125),
        r(4, Dest::Host, 0.3),
    ];
    (nodes, routes)
}

/// The single-thread reference bus over [`graph`] (no jitter).
pub fn reference(faults: &Faults) -> AudioBus {
    let (nodes, routes) = graph(0, 0, faults);
    let nodes = nodes.into_iter().map(|n| n as Box<dyn BusNode>).collect();
    AudioBus::new(nodes, routes).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stand_ins_are_stateful_and_the_graph_is_balanced() {
        let mut t = Tone::new(0.1, 2, 1, 1);
        let a = t.run_pass(&[]).unwrap();
        let b = t.run_pass(&[]).unwrap();
        assert_ne!(a, b, "the oscillator moves on");
        let mut e = Echo::new(1, 1);
        let y1 = e.run_pass(&[[1.0, 1.0]]).unwrap();
        let y2 = e.run_pass(&[[1.0, 1.0]]).unwrap();
        assert_eq!(y1, y2, "a fresh delay slot every frame");
        let mut bus = reference(&[]);
        bus.run(400).unwrap();
        assert!(bus.queued(4) < 16 && bus.queued(5) < 16 && bus.queued(6) < 16);
        assert!(bus.host.left.iter().any(|x| *x != 0.0));
    }

    #[test]
    fn a_jitter_node_raises_its_fault_at_the_chosen_pass_and_delegates_the_rest() {
        let inner: Box<dyn BusNode + Send> = Box::new(Tone::new(0.1, 1, 3, 1));
        let mut j = Jitter::new(inner, 5, 20, Some(Fault::Error(1)));
        assert_eq!((j.in_frames(), j.every()), (0, 3));
        assert!(!j.post(1, 2), "a tone takes no message");
        assert!(j.run_pass(&[]).is_ok());
        assert_eq!(j.run_pass(&[]).unwrap_err(), "boom at pass 1");
        let inner: Box<dyn BusNode + Send> = Box::new(Tone::new(0.1, 1, 1, 1));
        let mut p = Jitter::new(inner, 5, 0, Some(Fault::Panic(0)));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.run_pass(&[])));
        assert!(r.is_err());
    }
}
