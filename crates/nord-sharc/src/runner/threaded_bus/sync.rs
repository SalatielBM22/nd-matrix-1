//! What the worker threads and the coordinator share during one [`ThreadedBus::run`]: the epoch
//! counters and the wait loop.
//!
//! All ticks are absolute (the bus tick counter), so a second `run` continues where the first
//! ended. The counters:
//!
//! | Counter | Writer | Meaning |
//! |---|---|---|
//! | `done[w]` | worker `w` | ticks completed by worker `w` (`Release` after its pushes) |
//! | `gate` | coordinator | ticks `< gate` may run: `min(done) + depth`, the bounded run-ahead |
//! | `limit` | coordinator | the run ends at this tick (lowered to `gate` by an early stop) |
//! | `failed_at` | any worker | lowest tick in which a node failed, `u64::MAX` for none |
//! | `abort` | any thread | hard stop after an internal error, every wait returns |
//!
//! The wait loop spins, then yields the host core. It reads only atomics: no lock, no channel, no
//! allocation.
use super::telemetry::WaitStats;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

/// Spins before a waiting thread starts to yield. ASSUMED: 2^10 `spin_loop` hints (about 3 to
/// 15 us) is short against a pass (46 us budget, ms at today's speed) and keeps a host with fewer
/// cores than threads from burning the core of the thread it waits for. It changes timing only,
/// never a result. Would be confirmed by a wall-clock run on an oversubscribed host.
const SPINS: u32 = 1 << 10;

/// A failed node: the lowest `(tick, node)` of all failures is the error the run reports, whatever
/// the order the threads found them in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub tick: u64,
    pub node: usize,
    pub msg: String,
}

impl Failure {
    /// The ordering key of the reported failure.
    pub fn key(&self) -> (u64, usize) {
        (self.tick, self.node)
    }
}

/// How a wait ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// The condition holds.
    Ready,
    /// The run ends before this tick.
    Limit,
    /// A failure at a lower tick (or an abort) means this thread's tick will never be needed.
    Bail,
}

/// The shared counters.
pub struct Shared {
    pub done: Vec<AtomicU64>,
    pub gate: AtomicU64,
    pub limit: AtomicU64,
    pub failed_at: AtomicU64,
    pub abort: AtomicBool,
}

impl Shared {
    /// Counters for `workers` workers starting at tick `start`, ending at `end`, running ahead by
    /// at most `depth` ticks of the slowest worker.
    pub fn new(workers: usize, start: u64, end: u64, depth: u64) -> Self {
        Self {
            done: (0..workers).map(|_| AtomicU64::new(start)).collect(),
            gate: AtomicU64::new((start + depth).min(end)),
            limit: AtomicU64::new(end),
            failed_at: AtomicU64::new(u64::MAX),
            abort: AtomicBool::new(false),
        }
    }

    /// Ticks completed by every worker (`u64::MAX` for no worker).
    pub fn min_done(&self) -> u64 {
        self.done
            .iter()
            .map(|d| d.load(Ordering::Acquire))
            .min()
            .unwrap_or(u64::MAX)
    }

    /// Records a node failure at `tick` (keeps the lowest).
    pub fn fail(&self, tick: u64) {
        self.failed_at.fetch_min(tick, Ordering::AcqRel);
    }

    /// Spins (then yields) until `ready`, charging the time to `stats` only when it actually had
    /// to wait. `tick` is the tick of the waiting thread: a failure below it ends the wait with
    /// [`Wait::Bail`]; with `honour_limit` the end of the run ends it with [`Wait::Limit`].
    pub fn wait(
        &self,
        tick: u64,
        honour_limit: bool,
        stats: &mut WaitStats,
        ready: impl Fn(&Shared) -> bool,
    ) -> Wait {
        if ready(self) {
            return Wait::Ready;
        }
        let t0 = Instant::now();
        let mut spins = 0u32;
        let how = loop {
            if ready(self) {
                break Wait::Ready;
            }
            if self.abort.load(Ordering::Acquire) || self.failed_at.load(Ordering::Acquire) < tick {
                break Wait::Bail;
            }
            if honour_limit && tick >= self.limit.load(Ordering::Acquire) {
                break Wait::Limit;
            }
            spins += 1;
            if spins < SPINS {
                std::hint::spin_loop();
            } else {
                std::thread::yield_now();
            }
        };
        stats.ns += t0.elapsed().as_nanos() as u64;
        stats.stalls += 1;
        how
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn the_gate_starts_one_depth_ahead_and_never_past_the_end() {
        let s = Shared::new(2, 10, 100, 4);
        assert_eq!(s.gate.load(Ordering::Relaxed), 14);
        assert_eq!(s.min_done(), 10);
        let short = Shared::new(1, 10, 12, 4);
        assert_eq!(short.gate.load(Ordering::Relaxed), 12);
        assert_eq!(Shared::new(0, 0, 5, 1).min_done(), u64::MAX);
    }

    #[test]
    fn a_ready_wait_costs_nothing_and_a_blocked_one_is_counted() {
        let s = Arc::new(Shared::new(1, 0, 10, 1));
        let mut st = WaitStats::default();
        assert_eq!(s.wait(0, true, &mut st, |_| true), Wait::Ready);
        assert_eq!((st.ns, st.stalls), (0, 0));
        let s2 = s.clone();
        let h = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(5));
            s2.done[0].store(3, Ordering::Release);
        });
        let r = s.wait(0, true, &mut st, |s| s.done[0].load(Ordering::Acquire) >= 3);
        assert_eq!((r, st.stalls), (Wait::Ready, 1));
        assert!(st.ns > 0);
        h.join().unwrap();
    }

    #[test]
    fn a_lower_failure_an_abort_or_the_limit_end_a_wait() {
        let s = Shared::new(1, 0, 10, 1);
        let mut st = WaitStats::default();
        s.fail(5);
        s.fail(7);
        assert_eq!(s.failed_at.load(Ordering::Relaxed), 5, "keeps the lowest");
        assert_eq!(s.wait(6, true, &mut st, |_| false), Wait::Bail);
        // a failure in the waiter's own tick does not end the wait: the limit does
        let own = Shared::new(1, 0, 5, 1);
        own.fail(5);
        assert_eq!(own.wait(5, true, &mut st, |_| false), Wait::Limit);
        let a = Shared::new(1, 0, 10, 1);
        a.abort.store(true, Ordering::Release);
        assert_eq!(a.wait(0, false, &mut st, |_| false), Wait::Bail);
        let l = Shared::new(1, 0, 3, 1);
        assert_eq!(l.wait(3, true, &mut st, |_| false), Wait::Limit);
    }

    #[test]
    fn failures_order_by_tick_then_node() {
        let f = |tick, node| Failure {
            tick,
            node,
            msg: String::new(),
        };
        assert!(f(1, 9).key() < f(2, 0).key());
        assert!(f(2, 0).key() < f(2, 1).key());
    }
}
