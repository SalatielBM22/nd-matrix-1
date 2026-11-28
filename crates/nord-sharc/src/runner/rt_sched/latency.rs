//! Wake-up latency of a spinning thread: how long after a publisher stamps "now" does a thread
//! that spins on an atomic see it. This is the jitter the pass barrier pays on every tick, so it
//! is the number to compare with and without [`super::RtPolicy`].
//!
//! No `Sleep`, no parking: the waiter spins on an atomic and reads [`Instant`] (which is
//! `QueryPerformanceCounter` on Windows). Measurement tool only, never on the audio path; it
//! allocates its sample buffer before the loop starts.
//!
//! Provenance: ASSUMED that one publish/observe round trip on a quiet core is a fair proxy for the
//! barrier's wake-up cost; EMPIRICAL numbers go into `docs/research/windows-rt-scheduling.md`
//! once measured on Windows (not yet: nothing was run there).
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Percentile summary of latency samples, in nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Percentiles {
    pub count: usize,
    pub min: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub p999: u64,
    pub max: u64,
}

/// Nearest-rank percentile of an ascending slice: the smallest value with at least `q` of the
/// samples at or below it (`q` in `0.0..=1.0`). Empty slice: 0.
fn rank(sorted: &[u64], q: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((q * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[idx]
}

/// Sort `samples` in place and summarize them.
pub fn percentiles(samples: &mut [u64]) -> Percentiles {
    samples.sort_unstable();
    Percentiles {
        count: samples.len(),
        min: samples.first().copied().unwrap_or(0),
        p50: rank(samples, 0.50),
        p90: rank(samples, 0.90),
        p99: rank(samples, 0.99),
        p999: rank(samples, 0.999),
        max: samples.last().copied().unwrap_or(0),
    }
}

/// Spin until `ns` nanoseconds have passed (a gap between publishes, never a sleep).
fn spin_for(ns: u64) {
    let t = Instant::now();
    while (t.elapsed().as_nanos() as u64) < ns {
        std::hint::spin_loop();
    }
}

/// Why a measurement ended without samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LatencyError {
    /// A spin did not finish within the deadline (`what` was being waited for).
    Timeout(&'static str),
    /// The waiter thread panicked (`setup` or the loop), with its message.
    WaiterPanicked(String),
}

impl std::fmt::Display for LatencyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeout(what) => write!(f, "timed out waiting for {what}"),
            Self::WaiterPanicked(m) => write!(f, "the waiter thread panicked: {m}"),
        }
    }
}

impl std::error::Error for LatencyError {}

/// Default deadline for every spin of [`measure_wakeup`].
pub const SPIN_DEADLINE: Duration = Duration::from_secs(5);

/// `ack` value the waiter sets when it ends early (panic or timeout), so the publisher stops.
const DEAD: u64 = u64::MAX - 1;
/// `ack` value of "setup done, ready".
const READY: u64 = u64::MAX;

/// Spin until `done()`; false after `deadline`, or when `stop()` says the other side is gone.
/// The clock is read every 256 spins.
fn spin_until(deadline: Duration, stop: impl Fn() -> bool, done: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    let mut n = 0u32;
    while !done() {
        n = n.wrapping_add(1);
        if n.is_multiple_of(256) && (t.elapsed() > deadline || stop()) {
            return false;
        }
        std::hint::spin_loop();
    }
    true
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic".into())
}

/// Measure `iterations` wake-ups: a waiter thread spins on a sequence counter, the calling thread
/// publishes a timestamp every `gap_ns`, the waiter records `now - timestamp`. `setup` runs first
/// on the waiter thread (apply an [`super::RtPolicy`] there to measure its effect).
///
/// Every spin ends after `deadline`; a panic of the waiter (in `setup` or the loop) comes back as
/// [`LatencyError::WaiterPanicked`], never as an empty result. Returns the raw samples in publish
/// order (ns).
pub fn measure_wakeup<F>(
    iterations: usize,
    gap_ns: u64,
    deadline: Duration,
    setup: F,
) -> Result<Vec<u64>, LatencyError>
where
    F: FnOnce() + Send + 'static,
{
    let base = Instant::now();
    let (seq, stamp, ack) = (
        Arc::new(AtomicU64::new(0)),
        Arc::new(AtomicU64::new(0)),
        Arc::new(AtomicU64::new(0)),
    );
    let waiter = {
        let (seq, stamp, ack) = (seq.clone(), stamp.clone(), ack.clone());
        std::thread::spawn(move || -> Result<Vec<u64>, LatencyError> {
            let run = catch_unwind(AssertUnwindSafe(|| {
                setup();
                let mut out = Vec::with_capacity(iterations);
                ack.store(READY, Ordering::Release);
                for i in 1..=iterations as u64 {
                    let ok = spin_until(deadline, || false, || seq.load(Ordering::Acquire) >= i);
                    if !ok {
                        return Err(LatencyError::Timeout("the publisher"));
                    }
                    let now = base.elapsed().as_nanos() as u64;
                    out.push(now.saturating_sub(stamp.load(Ordering::Relaxed)));
                    ack.store(i, Ordering::Release);
                }
                Ok(out)
            }));
            let res = match run {
                Ok(r) => r,
                Err(p) => Err(LatencyError::WaiterPanicked(panic_text(p.as_ref()))),
            };
            if res.is_err() {
                ack.store(DEAD, Ordering::Release);
            }
            res
        })
    };
    let gone = || ack.load(Ordering::Acquire) == DEAD;
    let mut timed_out = None;
    if !spin_until(deadline, gone, || ack.load(Ordering::Acquire) == READY) {
        timed_out = Some("the waiter to be ready");
    } else {
        for i in 1..=iterations as u64 {
            spin_for(gap_ns);
            stamp.store(base.elapsed().as_nanos() as u64, Ordering::Relaxed);
            seq.store(i, Ordering::Release);
            if !spin_until(deadline, gone, || ack.load(Ordering::Acquire) == i) {
                timed_out = Some("the waiter to see a publish");
                break;
            }
        }
    }
    if timed_out.is_some() {
        // let a waiter that is still spinning on `seq` run out instead of waiting for its deadline
        seq.store(u64::MAX, Ordering::Release);
    }
    let joined = waiter
        .join()
        .unwrap_or_else(|p| Err(LatencyError::WaiterPanicked(panic_text(p.as_ref()))));
    match (joined, timed_out) {
        (Err(e @ LatencyError::WaiterPanicked(_)), _) => Err(e),
        (Ok(v), None) => Ok(v),
        (_, Some(what)) => Err(LatencyError::Timeout(what)),
        (Err(e), None) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_of_synthetic_samples() {
        // 1..=1000 ns, shuffled order must not matter
        let mut s: Vec<u64> = (1..=1000).rev().collect();
        let p = percentiles(&mut s);
        assert_eq!(p.count, 1000);
        assert_eq!((p.min, p.max), (1, 1000));
        assert_eq!(p.p50, 500);
        assert_eq!(p.p90, 900);
        assert_eq!(p.p99, 990);
        assert_eq!(p.p999, 999);
    }

    #[test]
    fn percentiles_edge_cases() {
        assert_eq!(percentiles(&mut []), Percentiles::default());
        let p = percentiles(&mut [7]);
        assert_eq!((p.min, p.p50, p.p999, p.max), (7, 7, 7, 7));
        // an outlier shows in the tail, not in the median
        let mut s = vec![10u64; 99];
        s.push(5_000);
        let p = percentiles(&mut s);
        assert_eq!((p.p50, p.p99, p.max), (10, 10, 5_000));
    }

    #[test]
    fn measure_wakeup_returns_one_ordered_sample_per_iteration() {
        let mut s = measure_wakeup(50, 2_000, SPIN_DEADLINE, || {}).unwrap();
        assert_eq!(s.len(), 50);
        let p = percentiles(&mut s);
        assert!(p.min <= p.p50 && p.p50 <= p.p99 && p.p99 <= p.max);
    }

    /// B3: a waiter that panics in `setup` is reported, not swallowed, and the publisher stops
    /// at once instead of spinning for the deadline.
    #[test]
    fn a_panicking_setup_is_reported_not_swallowed() {
        let e =
            measure_wakeup(10, 1_000, Duration::from_secs(60), || panic!("no policy")).unwrap_err();
        assert_eq!(e, LatencyError::WaiterPanicked("no policy".into()));
        assert!(e.to_string().contains("no policy"));
    }

    /// B3: a waiter that never becomes ready ends the measurement at the deadline. The deadline is
    /// zero, so the first clock check (after 256 spins) ends it; the sleep in `setup` is only
    /// there to keep the waiter busy and is orders of magnitude longer than those spins.
    #[test]
    fn a_stuck_waiter_times_out() {
        let e = measure_wakeup(10, 1_000, Duration::ZERO, || {
            std::thread::sleep(Duration::from_millis(400))
        })
        .unwrap_err();
        assert_eq!(e, LatencyError::Timeout("the waiter to be ready"));
    }
}
