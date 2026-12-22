//! A DSP bus node that can change its execution tier between passes and times every pass.
//!
//! `BusNode` exposes a node's core but not the pass engine behind it, and the audio bus files are
//! not this crate's, so [`TierNode`] owns the `CoreNode` itself (the same one `wrap_node` builds)
//! and implements `BusNode` by delegation. A [`NodeHandle`] shared with the engine carries the
//! requested tier in and the pass times and uop counters out.
//!
//! * The tier is applied at the start of the node's next pass, so a switch happens at a pass
//!   boundary, which the virtual clock fixes: the same inputs switch at the same state.
//! * `Uop` and `Native` arm the core with `arm_for` (`Core::enable_uop` on the code of the core,
//!   the pass idle pc as stop pc) and run `lean_pass_uop`; `Interp` disables the engine and runs
//!   `lean_pass`. Both leave the core in the state the other expects: `enable_uop` translates the
//!   memory as it is, `disable_uop` drops only the translation.
//! * SY and SMP nodes (`SyNode`, `SyModel::pass`) have no uop pass loop: they stay on the
//!   interpreter and report `effective = Interp`.

use crate::telemetry::{NodeTierReport, Series, StepSplit};
use crate::tiers::SharcTier;
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{BusNode, Frame};
use nord_sharc::runner::audio_bus_node::CoreNode;
use nord_sharc::runner::pass_sched::Engine;
use nord_sharc::runner::uop_pass::arm_for;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Instant;

fn code(t: SharcTier) -> u8 {
    match t {
        SharcTier::Interp => 0,
        SharcTier::Uop => 1,
        SharcTier::Native => 2,
        SharcTier::UopChecked => 3,
    }
}

fn decode(c: u8) -> SharcTier {
    match c {
        1 => SharcTier::Uop,
        2 => SharcTier::Native,
        3 => SharcTier::UopChecked,
        _ => SharcTier::Interp,
    }
}

#[derive(Default)]
struct Shared {
    want: AtomicU8,
    effective: AtomicU8,
    /// Lock-free: the pass path only does relaxed atomic stores and adds. The eight `split` cells
    /// are stored one by one, so a `report()` from another thread while a pass ends can read a
    /// mix of two passes (each cell is whole, the row may not be consistent); read it between
    /// ticks, as the engine's own `tier_report` does.
    series: Series,
    split: [AtomicU64; 8],
}

/// The engine's end of a [`TierNode`]: the requested tier in, the measurements out. Clones share
/// one node.
#[derive(Clone, Default)]
pub struct NodeHandle(Arc<Shared>);

impl NodeHandle {
    /// Asks for `tier` at the node's next pass.
    pub fn request(&self, tier: SharcTier) {
        self.0.want.store(code(tier), Ordering::Relaxed);
    }

    /// The tier last asked for.
    pub fn requested(&self) -> SharcTier {
        decode(self.0.want.load(Ordering::Relaxed))
    }

    /// The tier the node ran its last pass on.
    pub fn effective(&self) -> SharcTier {
        decode(self.0.effective.load(Ordering::Relaxed))
    }

    /// Drops the pass-time samples (the uop counters stay).
    pub fn reset_timing(&self) {
        self.0.series.reset();
    }

    /// The node's measurements under `name`.
    pub fn report(&self, name: &str) -> NodeTierReport {
        let uop = StepSplit::from_array(std::array::from_fn(|i| {
            self.0.split[i].load(Ordering::Relaxed)
        }));
        NodeTierReport {
            name: name.into(),
            requested: self.requested(),
            effective: self.effective(),
            native_active: uop.steps_native > 0,
            pass: self.0.series.summary(),
            uop,
        }
    }
}

enum Body {
    /// A mailbox pass node: tiers apply.
    Pass(Box<CoreNode>),
    /// Anything else (`SyNode`): interpreter only.
    Other(Box<dyn BusNode>),
}

/// A bus node with a switchable tier and a pass timer.
pub struct TierNode {
    body: Body,
    handle: NodeHandle,
    /// The tier the core is armed for now.
    applied: SharcTier,
    /// Uop counters of the periods that ended (the core resets them when it is disarmed).
    banked: StepSplit,
}

impl TierNode {
    /// A mailbox pass node on the interpreter; ask for another tier through the handle.
    pub fn pass(node: CoreNode) -> (Self, NodeHandle) {
        Self::with(Body::Pass(Box::new(node)))
    }

    /// A node without a uop pass loop (reports `Interp` whatever is asked).
    pub fn other(node: Box<dyn BusNode>) -> (Self, NodeHandle) {
        Self::with(Body::Other(node))
    }

    fn with(body: Body) -> (Self, NodeHandle) {
        let handle = NodeHandle::default();
        (
            Self {
                body,
                handle: handle.clone(),
                applied: SharcTier::Interp,
                banked: StepSplit::default(),
            },
            handle,
        )
    }

    fn live_split(&self) -> StepSplit {
        match &self.body {
            Body::Pass(n) if n.job.core.uop_enabled() => StepSplit::of(&n.job.core.uop_stats()),
            _ => StepSplit::default(),
        }
    }

    /// Moves the node to `want` if it is not there already. Only a pass node can leave `Interp`.
    fn sync(&mut self) -> Result<(), String> {
        let want = self.handle.requested();
        let Body::Pass(n) = &mut self.body else {
            return Ok(());
        };
        if want == self.applied {
            return Ok(());
        }
        let job = &mut n.job;
        if job.core.uop_enabled() {
            self.banked = self.banked.plus(&StepSplit::of(&job.core.uop_stats()));
        }
        job.core.disable_uop();
        job.engine = Engine::Interp;
        self.applied = SharcTier::Interp;
        let engine = match want {
            SharcTier::Interp => None,
            SharcTier::Uop => Some(Engine::Uop),
            SharcTier::Native => Some(Engine::UopNative),
            SharcTier::UopChecked => Some(Engine::UopChecked),
        };
        if let Some(e) = engine {
            arm_for(&mut job.core, e, 0, job.cfg.idle_pc, None)
                .map_err(|x| format!("{}: {x}", job.name))?;
            job.engine = e;
        }
        self.applied = want;
        Ok(())
    }
}

impl BusNode for TierNode {
    fn in_frames(&self) -> usize {
        match &self.body {
            Body::Pass(n) => n.in_frames(),
            Body::Other(n) => n.in_frames(),
        }
    }

    fn every(&self) -> u32 {
        match &self.body {
            Body::Pass(n) => n.every(),
            Body::Other(n) => n.every(),
        }
    }

    fn core_mut(&mut self) -> Option<&mut Core> {
        match &mut self.body {
            Body::Pass(n) => n.core_mut(),
            Body::Other(n) => n.core_mut(),
        }
    }

    fn set_pcm_feeds(&mut self, feeds: Vec<nord_sharc::runner::pcm_feed::PcmFeed>) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.set_pcm_feeds(feeds),
            Body::Other(n) => n.set_pcm_feeds(feeds),
        }
    }

    fn set_chain_stream(&mut self, base: u32, words: &[u32]) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.set_chain_stream(base, words),
            Body::Other(n) => n.set_chain_stream(base, words),
        }
    }

    fn load_ext(&mut self, base: u32, words: &[u32]) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.load_ext(base, words),
            Body::Other(n) => n.load_ext(base, words),
        }
    }

    fn set_bus_tap(&mut self, tap: nord_sharc::runner::live_bus::BusTap) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.set_bus_tap(tap),
            Body::Other(n) => n.set_bus_tap(tap),
        }
    }

    fn set_service_feed(&mut self, on: bool) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.set_service_feed(on),
            Body::Other(n) => n.set_service_feed(on),
        }
    }

    fn checksum_skipped(&self) -> u64 {
        match &self.body {
            Body::Pass(n) => n.checksum_skipped(),
            Body::Other(n) => n.checksum_skipped(),
        }
    }

    fn set_pace_after(&mut self, calls: u64, pace: usize) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.set_pace_after(calls, pace),
            Body::Other(n) => n.set_pace_after(calls, pace),
        }
    }

    fn port_frames(&self) -> usize {
        match &self.body {
            Body::Pass(n) => n.port_frames(),
            Body::Other(n) => n.port_frames(),
        }
    }

    fn detach_input(&mut self) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.detach_input(),
            Body::Other(n) => n.detach_input(),
        }
    }

    fn set_voice_tap(&mut self, on: bool) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.set_voice_tap(on),
            Body::Other(n) => n.set_voice_tap(on),
        }
    }

    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        self.run_pass_with_ports(input, &[])
    }

    fn run_pass_with_ports(
        &mut self,
        input: &[Frame],
        ports: &[(u32, &[Frame])],
    ) -> Result<Vec<Frame>, String> {
        self.sync()?;
        let t = Instant::now();
        let out = match &mut self.body {
            Body::Pass(n) => n.run_pass_with_ports(input, ports),
            Body::Other(n) => n.run_pass_with_ports(input, ports),
        };
        let ns = t.elapsed().as_nanos() as u64;
        let split = self.banked.plus(&self.live_split());
        let s = &self.handle.0;
        s.effective.store(code(self.applied), Ordering::Relaxed);
        s.series.record(ns);
        for (cell, v) in s.split.iter().zip(split.to_array()) {
            cell.store(v, Ordering::Relaxed);
        }
        out
    }

    fn post(&mut self, word1: u32, word2: u32) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.post(word1, word2),
            Body::Other(n) => n.post(word1, word2),
        }
    }

    fn port_output(&self, port: u32) -> &[Frame] {
        match &self.body {
            Body::Pass(n) => n.port_output(port),
            Body::Other(n) => n.port_output(port),
        }
    }

    fn set_layer_ports(&mut self, on: bool) -> bool {
        match &mut self.body {
            Body::Pass(n) => n.set_layer_ports(on),
            Body::Other(n) => n.set_layer_ports(on),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tier_fixtures::{pass_node, SyntheticOther};

    #[test]
    fn codes_round_trip() {
        for t in [SharcTier::Interp, SharcTier::Uop, SharcTier::Native] {
            assert_eq!(decode(code(t)), t);
        }
        assert_eq!(decode(200), SharcTier::Interp);
    }

    #[test]
    fn a_pass_node_arms_on_request_times_each_pass_and_banks_the_counters_when_disarmed() {
        let (mut n, h) = pass_node("p");
        n.run_pass(&[]).unwrap();
        assert_eq!(
            (h.requested(), h.effective()),
            (SharcTier::Interp, SharcTier::Interp)
        );
        assert!(!n.core_mut().unwrap().uop_enabled());
        h.request(SharcTier::Uop);
        n.run_pass(&[]).unwrap();
        assert!(n.core_mut().unwrap().uop_enabled());
        assert_eq!(h.effective(), SharcTier::Uop);
        let armed = h.report("p");
        assert!(armed.uop.passes >= 1, "{armed:?}");
        h.request(SharcTier::Interp);
        n.run_pass(&[]).unwrap();
        assert!(!n.core_mut().unwrap().uop_enabled());
        let after = h.report("p");
        assert_eq!(after.pass.n, 3);
        assert!(
            after.uop.passes >= armed.uop.passes,
            "the counters of the armed period survive the disarm: {after:?}"
        );
    }

    #[test]
    fn a_node_without_a_uop_pass_loop_stays_on_the_interpreter_whatever_is_asked() {
        let (mut n, h) = TierNode::other(Box::new(SyntheticOther));
        h.request(SharcTier::Uop);
        n.run_pass(&[]).unwrap();
        let r = h.report("sy");
        assert_eq!(
            (r.requested, r.effective),
            (SharcTier::Uop, SharcTier::Interp)
        );
        assert_eq!(r.uop, StepSplit::default());
        assert!(n.core_mut().is_none() && n.in_frames() == 0 && n.every() == 1);
        assert!(!n.post(1, 2));
    }

    #[test]
    fn an_unavailable_native_tier_is_an_error_naming_the_feature() {
        let (mut n, h) = pass_node("p");
        h.request(SharcTier::Native);
        let r = n.run_pass(&[]);
        if cfg!(feature = "uop-native") {
            assert!(r.is_ok(), "{r:?}");
        } else {
            let e = r.unwrap_err();
            assert!(e.contains("uop-native") && e.starts_with("p:"), "{e}");
        }
    }

    #[test]
    fn native_active_follows_the_native_blocks_that_really_ran() {
        let (mut n, h) = pass_node("p");
        h.request(SharcTier::Uop);
        for _ in 0..3 {
            n.run_pass(&[]).unwrap();
        }
        let r = h.report("p");
        assert!(
            r.uop.steps_uop > 0 && !r.native_active,
            "tier 1 has no native blocks: {r:?}"
        );
        if cfg!(feature = "uop-native") {
            let (mut n, h) = pass_node("p");
            h.request(SharcTier::Native);
            for _ in 0..3 {
                n.run_pass(&[]).unwrap();
            }
            let r = h.report("p");
            assert_eq!(r.native_active, r.uop.steps_native > 0, "{r:?}");
            assert_eq!(r.requested, SharcTier::Native);
        }
    }

    #[test]
    fn other_node_forwards_layer_ports_and_run_pass_with_ports() {
        type PortLog = Arc<std::sync::Mutex<Vec<(u32, Vec<Frame>)>>>;
        let saw_ports: PortLog = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taps = Arc::new(std::sync::Mutex::new(Vec::new()));
        struct Ported {
            layer_ports: bool,
            taps: Arc<std::sync::Mutex<Vec<bool>>>,
            port_out: Vec<Frame>,
            saw_ports: PortLog,
        }
        impl BusNode for Ported {
            fn in_frames(&self) -> usize {
                0
            }
            fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
                Ok(vec![[0.1, -0.1]])
            }
            fn run_pass_with_ports(
                &mut self,
                input: &[Frame],
                ports: &[(u32, &[Frame])],
            ) -> Result<Vec<Frame>, String> {
                *self.saw_ports.lock().unwrap() =
                    ports.iter().map(|(p, f)| (*p, f.to_vec())).collect();
                self.run_pass(input)
            }
            fn port_output(&self, port: u32) -> &[Frame] {
                if self.layer_ports && port == 7 {
                    &self.port_out
                } else {
                    &[]
                }
            }
            fn set_layer_ports(&mut self, on: bool) -> bool {
                self.layer_ports = on;
                true
            }
            fn set_voice_tap(&mut self, on: bool) -> bool {
                self.taps.lock().unwrap().push(on);
                true
            }
        }

        let (mut n, _) = TierNode::other(Box::new(Ported {
            layer_ports: false,
            taps: taps.clone(),
            port_out: vec![[0.5, -0.5]],
            saw_ports: saw_ports.clone(),
        }));
        assert!(n.port_output(7).is_empty());
        assert!(n.set_voice_tap(true));
        assert!(n.set_voice_tap(false));
        assert_eq!(
            *taps.lock().unwrap(),
            vec![true, false],
            "the tier wrapper forwards the value, not a constant"
        );
        assert!(n.set_layer_ports(true));
        assert_eq!(n.port_output(7), &[[0.5, -0.5]]);
        let extra = [[0.25, -0.25]];
        let out = n.run_pass_with_ports(&[], &[(9, &extra)]).unwrap();
        assert_eq!(out, vec![[0.1, -0.1]]);
        assert_eq!(*saw_ports.lock().unwrap(), vec![(9, vec![[0.25, -0.25]])]);
    }
}
