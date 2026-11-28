//! The engine digest split into the part ARM0 owns and the part the DSP chips own, and a digest of
//! when each message reached a chip (audit row A01, `docs/research/arm-tick-budget.md`).
//!
//! [`LleEngine::digest`] mixes everything into one number, so a change of the ARM instruction
//! budget always changes it (the ARM state hash differs). To say whether the budget changed what
//! the SHARC cores computed, the parts are listed one by one: the host audio, the ARM state, the
//! routing counters, each core's registers and data window, and the pass at which each message was
//! delivered. [`LleEngine::digest`] itself is unchanged.

use crate::arm::ArmHost;
use crate::engine::{core_digest, LleEngine, LoggedMsg};

const FNV: u64 = 0xCBF2_9CE4_8422_2325;
const PRIME: u64 = 0x100_0000_01B3;

fn mix(h: &mut u64, v: u64) {
    *h = (*h ^ v).wrapping_mul(PRIME);
}

/// The parts of [`LleEngine::digest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DigestParts {
    /// Host stereo buffers.
    pub host: u64,
    /// `ArmHost::state_hash`.
    pub arm: u64,
    /// Messages routed, passes run, messages skipped or counted.
    pub counters: u64,
    /// `(node name, core_digest)` of every node that has a core, in bus order.
    pub nodes: Vec<(String, u64)>,
}

/// FNV-1a of every logged message with the node pass it was delivered before: equal only when the
/// same words reach the same nodes in the same passes in the same order.
pub fn delivery_digest(log: &[LoggedMsg]) -> u64 {
    let mut h = FNV;
    for m in log {
        for v in [m.node as u64, m.pass, u64::from(m.word), u64::from(m.value)] {
            mix(&mut h, v);
        }
    }
    h
}

/// Delivery pass of the first message and of the 10th, 50th, 90th percentile and the last one
/// (nearest rank over the passes sorted), `None` for an empty log. Shows how late a burst arrives.
pub fn delivery_passes(log: &[LoggedMsg]) -> Option<[u64; 5]> {
    let mut p: Vec<u64> = log.iter().map(|m| m.pass).collect();
    p.sort_unstable();
    let at = |per_mille: usize| p[((p.len() * per_mille).div_ceil(1000)).max(1) - 1];
    (!p.is_empty()).then(|| [p[0], at(100), at(500), at(900), p[p.len() - 1]])
}

/// FNV-1a of the same messages sorted by `(node, word, value)` and without the pass: equal when the
/// same words reach the same nodes whatever the order and the pass.
pub fn content_digest(log: &[LoggedMsg]) -> u64 {
    let mut s: Vec<(usize, u32, u32)> = log.iter().map(|m| (m.node, m.word, m.value)).collect();
    s.sort_unstable();
    let mut h = FNV;
    for (n, w, v) in s {
        for x in [n as u64, u64::from(w), u64::from(v)] {
            mix(&mut h, x);
        }
    }
    h
}

impl<A: ArmHost> LleEngine<A> {
    /// The digest split into its parts (the cores are read with `dm_peek`, no side effect).
    pub fn digest_parts(&mut self) -> DigestParts {
        let mut host = FNV;
        for s in self.bus.host.left.iter().chain(&self.bus.host.right) {
            mix(&mut host, u64::from(s.to_bits()));
        }
        let mut counters = FNV;
        for v in [
            self.stats.messages,
            self.clock.passes,
            self.router.skipped + self.router.counted,
        ] {
            mix(&mut counters, v);
        }
        let names = self.node_names().to_vec();
        let nodes = self
            .bus
            .nodes_mut()
            .iter_mut()
            .enumerate()
            .filter_map(|(i, n)| n.core_mut().map(|c| (names[i].clone(), core_digest(c))))
            .collect();
        DigestParts {
            host,
            arm: self.arm.state_hash(),
            counters,
            nodes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(node: usize, pass: u64, word: u32, value: u32) -> LoggedMsg {
        LoggedMsg {
            node,
            pass,
            word,
            value,
        }
    }

    #[test]
    fn the_delivery_digest_sees_the_pass_and_the_content_digest_does_not() {
        let a = [m(0, 3, 0x90000, 1), m(1, 3, 0x90001, 2)];
        let later = [m(0, 9, 0x90000, 1), m(1, 9, 0x90001, 2)];
        let swapped = [a[1], a[0]];
        assert_ne!(delivery_digest(&a), delivery_digest(&later));
        assert_ne!(delivery_digest(&a), delivery_digest(&swapped));
        assert_eq!(content_digest(&a), content_digest(&later));
        assert_eq!(content_digest(&a), content_digest(&swapped));
        assert_ne!(
            content_digest(&a),
            content_digest(&[m(0, 3, 0x90000, 1), m(1, 3, 0x90001, 3)])
        );
        assert_ne!(content_digest(&a), content_digest(&[]));
    }

    #[test]
    fn delivery_passes_are_the_first_the_deciles_and_the_last() {
        assert_eq!(delivery_passes(&[]), None);
        let log: Vec<LoggedMsg> = (1..=10).map(|p| m(0, p, 0, 0)).rev().collect();
        assert_eq!(delivery_passes(&log), Some([1, 1, 5, 9, 10]));
        assert_eq!(delivery_passes(&log[..1]), Some([10; 5]));
    }

    #[test]
    fn the_parts_of_an_engine_without_chips_follow_the_arm_and_the_counters() {
        use crate::arm::FakeArm;
        use crate::engine::Precision;
        let run = |ticks| {
            let mut e =
                LleEngine::new(FakeArm::default(), vec![], vec![], Precision::Exact).unwrap();
            e.run_ticks(ticks).unwrap();
            (e.digest_parts(), e.digest())
        };
        let (a, da) = run(5);
        let (b, db) = run(5);
        assert_eq!((&a, da), (&b, db), "equal runs give equal parts");
        assert!(a.nodes.is_empty());
        let (c, dc) = run(50);
        assert_ne!(a.counters, c.counters, "the pass counter moved");
        assert_ne!(da, dc);
    }
}
