//! Per-thread busy and wait time of a [`ThreadedBus::run`](super::ThreadedBus::run), for the gate
//! tool that computes the speedup. Wall-clock measurements: they are returned beside the audio and
//! never enter the digest ([`super::digest`]).

/// Time a thread spent waiting at a synchronisation point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaitStats {
    /// Nanoseconds spent in waits that had to block (a wait whose condition already held costs
    /// nothing and is not counted).
    pub ns: u64,
    /// Number of waits that had to block.
    pub stalls: u64,
}

/// One worker thread of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadStats {
    /// Thread index.
    pub thread: usize,
    /// Bus nodes this thread runs, ascending.
    pub nodes: Vec<usize>,
    /// Ticks the thread completed.
    pub ticks: u64,
    /// Node passes the thread ran.
    pub passes: u64,
    /// Nanoseconds inside node passes (the input pop, the pass, the level statistics).
    pub busy_ns: u64,
    /// Nanoseconds blocked on the gate, on a producer or on a full ring.
    pub wait_ns: u64,
    /// Waits that blocked.
    pub stalls: u64,
}

/// What one run measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunTelemetry {
    /// Ticks the run completed.
    pub ticks: u64,
    /// Wall time of the run (spawn to join), nanoseconds.
    pub wall_ns: u64,
    /// Time the coordinator (the calling thread, which also consumes the host routes) waited for
    /// the workers, nanoseconds.
    pub coord_wait_ns: u64,
    /// One entry per worker thread.
    pub threads: Vec<ThreadStats>,
}

impl RunTelemetry {
    /// Busy time summed over all threads: the work a single thread would have had to do (plus the
    /// small cost of the exchange).
    pub fn busy_ns(&self) -> u64 {
        self.threads.iter().map(|t| t.busy_ns).sum()
    }

    /// Busy time of the busiest thread: no schedule of this placement is faster than this.
    pub fn critical_busy_ns(&self) -> u64 {
        self.threads.iter().map(|t| t.busy_ns).max().unwrap_or(0)
    }

    /// Wall-clock speedup over a single-thread run that took `serial_wall_ns`.
    pub fn speedup_vs(&self, serial_wall_ns: u64) -> f64 {
        serial_wall_ns as f64 / self.wall_ns.max(1) as f64
    }

    /// Best speedup this placement allows when the exchange is free: all busy time over the
    /// busiest thread's.
    pub fn ideal_speedup(&self) -> f64 {
        self.busy_ns() as f64 / self.critical_busy_ns().max(1) as f64
    }

    /// Average number of threads busy at once: busy time over wall time.
    pub fn parallelism(&self) -> f64 {
        self.busy_ns() as f64 / self.wall_ns.max(1) as f64
    }

    /// Share of the thread-seconds spent in passes: `parallelism / threads`.
    pub fn efficiency(&self) -> f64 {
        self.parallelism() / self.threads.len().max(1) as f64
    }

    /// Wall time per tick, nanoseconds.
    pub fn ns_per_tick(&self) -> f64 {
        self.wall_ns as f64 / self.ticks.max(1) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(busy: u64, wait: u64) -> ThreadStats {
        ThreadStats {
            busy_ns: busy,
            wait_ns: wait,
            ..ThreadStats::default()
        }
    }

    #[test]
    fn totals_speedups_and_efficiency_follow_from_the_threads() {
        let r = RunTelemetry {
            ticks: 10,
            wall_ns: 400,
            coord_wait_ns: 0,
            threads: vec![t(300, 100), t(200, 200), t(100, 300)],
        };
        assert_eq!((r.busy_ns(), r.critical_busy_ns()), (600, 300));
        assert!((r.ideal_speedup() - 2.0).abs() < 1e-12);
        assert!((r.parallelism() - 1.5).abs() < 1e-12);
        assert!((r.efficiency() - 0.5).abs() < 1e-12);
        assert!((r.speedup_vs(800) - 2.0).abs() < 1e-12);
        assert!((r.ns_per_tick() - 40.0).abs() < 1e-12);
    }

    #[test]
    fn an_empty_run_divides_by_nothing() {
        let r = RunTelemetry::default();
        assert_eq!((r.busy_ns(), r.critical_busy_ns()), (0, 0));
        assert!(r.speedup_vs(0).is_finite() && r.efficiency().is_finite());
        assert!(r.ideal_speedup().is_finite() && r.ns_per_tick().is_finite());
    }
}
