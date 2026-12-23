//! Configuration of a [`ThreadedBus`](super::ThreadedBus): which node runs on which thread and the
//! sizes of the pre-allocated buffers. None of it changes the audio, only the timing.

/// Which nodes share a worker thread. Whatever the placement, the host buffer and the digest are
/// the same (the threaded-bus tests run 1..N threads against the single-thread bus).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    /// One thread per node (per chip core).
    PerNode,
    /// `n` threads (at least 1, at most one per node); node `i` on thread `i % n`.
    Threads(usize),
    /// Explicit groups, one thread each; every node must appear exactly once. Nodes of a group run
    /// in ascending index order.
    Groups(Vec<Vec<usize>>),
}

impl Placement {
    /// Packs nodes of cost `weights[i]` onto `threads` threads, longest first onto the least loaded
    /// thread (ties go to the lower node and thread index, so the result is deterministic). The
    /// weight of a node is its host time per tick: the time of one pass divided by `every()`.
    pub fn balanced(weights: &[u64], threads: usize) -> Self {
        let n = threads.clamp(1, weights.len().max(1));
        let mut order: Vec<usize> = (0..weights.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(weights[i]), i));
        let mut load = vec![0u64; n];
        let mut groups = vec![Vec::new(); n];
        for i in order {
            let t = (0..n).min_by_key(|&t| (load[t], t)).unwrap_or(0);
            load[t] += weights[i];
            groups[t].push(i);
        }
        groups.iter_mut().for_each(|g| g.sort_unstable());
        groups.retain(|g| !g.is_empty());
        Self::Groups(groups)
    }

    /// The worker groups for a bus of `nodes` nodes.
    pub fn groups(&self, nodes: usize) -> Result<Vec<Vec<usize>>, String> {
        match self {
            Self::PerNode => Ok((0..nodes).map(|i| vec![i]).collect()),
            Self::Threads(n) => {
                let n = (*n).clamp(1, nodes.max(1));
                let mut g = vec![Vec::new(); n];
                for i in 0..nodes {
                    g[i % n].push(i);
                }
                g.retain(|x| !x.is_empty());
                Ok(g)
            }
            Self::Groups(g) => {
                let mut seen = vec![false; nodes];
                for &i in g.iter().flatten() {
                    match seen.get_mut(i) {
                        None => return Err(format!("placement names node {i} of {nodes}")),
                        Some(s) if *s => return Err(format!("placement names node {i} twice")),
                        Some(s) => *s = true,
                    }
                }
                if let Some(i) = seen.iter().position(|s| !s) {
                    return Err(format!("placement leaves node {i} without a thread"));
                }
                if g.iter().any(|x| x.is_empty()) {
                    return Err("placement has an empty thread group".into());
                }
                let mut g = g.clone();
                g.iter_mut().for_each(|x| x.sort_unstable());
                Ok(g)
            }
        }
    }
}

/// Sizes and placement. Defaults are ASSUMED (no measurement chose them) and only bound memory and
/// run-ahead, never the result: a run that exceeds `slot_frames` or `fifo_frames` fails with a
/// named error instead of allocating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub placement: Placement,
    /// How many ticks the fastest thread may run ahead of the slowest (at least 1; 1 is a barrier
    /// per tick). ASSUMED 4: the exchange has one tick of latency per hop, so a few ticks of slack
    /// hide the 2 : 1 pass rate of the tone and FX chips without growing the rings.
    pub depth: usize,
    /// Frames one pass of any node may produce.
    /// VERIFIED: 4 frames per FX pass = `fx_run::FRAMES_PER_PASS` (source: `docs/research/sharc-audio-bus.md`
    /// section 3, row "Frames per pass"), checked by test `the_default_slot_holds_one_pass_of_every_node_kind`,
    /// which pins `lle_system::FX_FRAMES` to that constant, exact.
    /// VERIFIED (research doc only, no test here): 2 frames per tone pass, `pno-full-pass.md` s1
    /// (local-image run); the code that depends on it is `sy_rate` and `tone_tap`.
    /// ASSUMED: the default 16, headroom for nodes not yet on the bus; a larger pass is an error
    /// that names this field, so a wrong value cannot corrupt a run.
    pub slot_frames: usize,
    /// Frames the input FIFO of a node holds. ASSUMED 1024; a balanced graph keeps a few frames,
    /// only a graph that routes more frames into a node than it consumes ever fills it.
    pub fifo_frames: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            placement: Placement::PerNode,
            depth: 4,
            slot_frames: 16,
            fifo_frames: 1024,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_node_and_round_robin_placements_cover_every_node_once() {
        assert_eq!(
            Placement::PerNode.groups(3),
            Ok(vec![vec![0], vec![1], vec![2]])
        );
        assert_eq!(
            Placement::Threads(2).groups(5),
            Ok(vec![vec![0, 2, 4], vec![1, 3]])
        );
        assert_eq!(
            Placement::Threads(9).groups(2),
            Ok(vec![vec![0], vec![1]]),
            "never more threads than nodes"
        );
        assert_eq!(Placement::Threads(0).groups(2), Ok(vec![vec![0, 1]]));
        assert_eq!(Placement::PerNode.groups(0), Ok(vec![]));
        assert_eq!(Placement::Threads(3).groups(0), Ok(vec![]));
    }

    #[test]
    fn explicit_groups_are_checked_and_sorted() {
        let g = |v: Vec<Vec<usize>>| Placement::Groups(v).groups(3);
        assert_eq!(g(vec![vec![2, 0], vec![1]]), Ok(vec![vec![0, 2], vec![1]]));
        assert!(g(vec![vec![0, 1]]).unwrap_err().contains("node 2 without"));
        assert!(g(vec![vec![0, 1], vec![1, 2]])
            .unwrap_err()
            .contains("twice"));
        assert!(g(vec![vec![0, 1, 2, 3]])
            .unwrap_err()
            .contains("node 3 of 3"));
        assert!(g(vec![vec![0, 1, 2], vec![]])
            .unwrap_err()
            .contains("empty"));
    }

    #[test]
    fn balanced_packs_the_heaviest_first_and_is_deterministic() {
        // weights 8 5 4 3 2: two threads -> {8, 3} = 11 and {5, 4, 2} = 11
        let p = Placement::balanced(&[8, 5, 4, 3, 2], 2);
        assert_eq!(p, Placement::Groups(vec![vec![0, 3], vec![1, 2, 4]]));
        assert_eq!(p, Placement::balanced(&[8, 5, 4, 3, 2], 2));
        let one = Placement::balanced(&[1, 2, 3], 1);
        assert_eq!(one, Placement::Groups(vec![vec![0, 1, 2]]));
        let many = Placement::balanced(&[1, 1], 8);
        assert_eq!(many, Placement::Groups(vec![vec![0], vec![1]]));
        assert!(p.groups(5).is_ok());
    }

    #[test]
    fn the_default_slot_holds_one_pass_of_every_node_kind() {
        use crate::runner::{
            fx_run::FRAMES_PER_PASS, lle_system::FX_FRAMES, sy_rate::SMP_ISRS_PER_PASS,
        };
        assert_eq!(
            FX_FRAMES, FRAMES_PER_PASS,
            "the bus and the FX core agree on 4 frames"
        );
        let slot = Config::default().slot_frames;
        assert!(slot >= FRAMES_PER_PASS && slot >= SMP_ISRS_PER_PASS as usize);
    }

    #[test]
    fn the_default_is_one_thread_per_node_with_a_few_ticks_of_slack() {
        let c = Config::default();
        assert_eq!(c.placement, Placement::PerNode);
        assert!(c.depth >= 1 && c.slot_frames >= 4 && c.fifo_frames >= 64);
    }
}
