//! Host background load of `lle-gates`: sampled while this process is idle, so the figure is what
//! OTHER processes use. Linux reads `/proc/stat`, Windows `GetSystemTimes`; elsewhere the load is
//! unknown, and an unknown load is not below the limit (as in `arm_sb_ab.rs`).

use std::time::Duration;

/// Highest background load, in percent of all CPU time, at which timings are valid.
///
/// ASSUMED: 10 %. The A/B protocol of `arm_sb_ab.rs` uses 25 %, but 25 % of all CPU time lets about
/// eight busy threads through on a 32-thread host; 10 % is one to three. What would confirm it: a
/// run of the same engine under a known background load showing when its median moves outside its
/// own min..max band.
pub const LOAD_LIMIT_PCT: f64 = 10.0;

/// Whether a sampled load allows a valid timing; `None` (unknown) does not.
pub fn load_ok(load: Option<f64>, limit: f64) -> bool {
    matches!(load, Some(l) if l <= limit)
}

/// Busy percent between two `(idle, total)` counter readings; `None` when time did not advance.
pub fn busy_pct(a: (u64, u64), b: (u64, u64)) -> Option<f64> {
    let total = b.1.checked_sub(a.1).filter(|t| *t > 0)?;
    let idle = b.0.saturating_sub(a.0).min(total);
    Some(100.0 * (total - idle) as f64 / total as f64)
}

#[cfg(any(target_os = "linux", test))]
/// `(idle, total)` of the aggregate `cpu` line of `/proc/stat` (idle counts `idle + iowait`).
pub fn parse_proc_stat(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let f: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .map(|x| x.parse().ok())
        .collect::<Option<_>>()?;
    if f.len() < 4 {
        return None;
    }
    // user nice system idle iowait irq softirq steal: guest time is already inside user
    let total: u64 = f.iter().take(8).sum();
    Some((f[3] + f.get(4).copied().unwrap_or(0), total))
}

#[cfg(windows)]
fn counters() -> Option<(u64, u64)> {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime {
        lo: u32,
        hi: u32,
    }
    extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    }
    let (mut i, mut k, mut u) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    // SAFETY: GetSystemTimes writes three FILETIME structs through valid pointers.
    if unsafe { GetSystemTimes(&mut i, &mut k, &mut u) } == 0 {
        return None;
    }
    let v = |t: FileTime| (u64::from(t.hi) << 32) | u64::from(t.lo);
    // kernel time includes idle time
    Some((v(i), v(k) + v(u)))
}

#[cfg(target_os = "linux")]
fn counters() -> Option<(u64, u64)> {
    parse_proc_stat(&std::fs::read_to_string("/proc/stat").ok()?)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn counters() -> Option<(u64, u64)> {
    None
}

/// CPU time of this process in the same unit as [`counters`] (jiffies on Linux, 100 ns on Windows).
#[cfg(windows)]
fn own_cpu() -> u64 {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime {
        lo: u32,
        hi: u32,
    }
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(
            p: isize,
            create: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    let mut t = [FileTime::default(); 4];
    // SAFETY: GetProcessTimes writes four FILETIME structs through valid pointers.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut t[0],
            &mut t[1],
            &mut t[2],
            &mut t[3],
        )
    };
    let v = |t: FileTime| (u64::from(t.hi) << 32) | u64::from(t.lo);
    if ok == 0 {
        0
    } else {
        v(t[2]) + v(t[3])
    }
}

/// `utime + stime` of `/proc/<pid>/stat` text: the fields after the last `)` start at field 3.
#[cfg(any(target_os = "linux", test))]
pub fn parse_self_stat(text: &str) -> Option<u64> {
    let rest = &text[text.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
}

#[cfg(target_os = "linux")]
fn own_cpu() -> u64 {
    std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|t| parse_self_stat(&t))
        .unwrap_or(0)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn own_cpu() -> u64 {
    0
}

/// System and own CPU counters at one moment, to observe the load DURING a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    sys: Option<(u64, u64)>,
    own: u64,
}

pub fn mark() -> Mark {
    Mark {
        sys: counters(),
        own: own_cpu(),
    }
}

/// Ticks per second of the system counters: `USER_HZ` on Linux, 100 ns units on Windows.
#[cfg(windows)]
const COUNTER_HZ: u64 = 10_000_000;
#[cfg(not(windows))]
const COUNTER_HZ: u64 = 100;

/// Fewest system ticks (all CPUs together) an interval must span for its load to be believed: two
/// CPU-seconds. ASSUMED: the counters advance in whole ticks (10 ms on Linux, about 15 ms on
/// Windows) and this process's own time is read from a separate counter with the same granularity,
/// so a shorter interval has an error of several percent. What would confirm it: the reading of a
/// known idle host over intervals of this length staying within 1 %.
const MIN_TOTAL: u64 = 2 * COUNTER_HZ;

/// What the system counters say about the load of other processes during an interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum During {
    /// Percent of all CPU time used by other processes.
    Pct(f64),
    /// The interval was too short for the counters to resolve: only the idle windows around it speak.
    TooShort,
    /// This platform has no counters: the load is unknown.
    Unavailable,
}

/// The load of other processes between two marks: the busy time of the system minus this process's
/// own CPU time, over the elapsed total.
pub fn other_busy(a: Mark, b: Mark) -> During {
    let (Some((ia, ta)), Some((ib, tb))) = (a.sys, b.sys) else {
        return During::Unavailable;
    };
    let total = tb.saturating_sub(ta);
    if total < MIN_TOTAL {
        return During::TooShort;
    }
    let busy = total.saturating_sub(ib.saturating_sub(ia).min(total));
    let other = busy.saturating_sub(b.own.saturating_sub(a.own));
    During::Pct(100.0 * other as f64 / total as f64)
}

/// The load of other processes since `since`.
pub fn load_since(since: Mark) -> During {
    other_busy(since, mark())
}

/// Background load over `window`, sleeping in it (this process uses no CPU meanwhile); `None`
/// when the platform has no counter.
pub fn sample(window: Duration) -> Option<f64> {
    let a = counters()?;
    std::thread::sleep(window);
    busy_pct(a, counters()?)
}

/// The loads of one measurement: before it, before every run, after it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadLog {
    pub before: Option<f64>,
    pub runs: Vec<Option<f64>>,
    pub after: Option<f64>,
}

impl LoadLog {
    /// The highest sample, `None` when any sample is unknown or there is none.
    pub fn peak(&self) -> Option<f64> {
        let all: Vec<Option<f64>> = std::iter::once(self.before)
            .chain(self.runs.iter().copied())
            .chain(std::iter::once(self.after))
            .collect();
        let mut peak = 0.0f64;
        for l in all {
            peak = peak.max(l?);
        }
        Some(peak)
    }

    /// Runs (by index) whose sampled load is above `limit` or unknown.
    pub fn flagged_runs(&self, limit: f64) -> Vec<usize> {
        (0..self.runs.len())
            .filter(|i| !load_ok(self.runs[*i], limit))
            .collect()
    }

    /// Whether every sample is within `limit`: only then are timings valid.
    pub fn valid(&self, limit: f64) -> bool {
        self.peak().is_some_and(|p| p <= limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4 5 6 7 8 9 10\n";

    #[test]
    fn the_aggregate_cpu_line_gives_idle_and_total() {
        assert_eq!(parse_proc_stat(STAT), Some((850, 1000)));
        assert_eq!(parse_proc_stat("cpu0 1 2 3 4\n"), None, "no aggregate line");
        assert_eq!(parse_proc_stat("cpu  1 2\n"), None, "too few fields");
        assert_eq!(parse_proc_stat("cpu  a b c d\n"), None, "not numbers");
    }

    #[test]
    fn busy_percent_is_the_non_idle_share_of_the_interval() {
        assert_eq!(busy_pct((850, 1000), (1050, 1400)), Some(50.0));
        assert_eq!(busy_pct((0, 10), (0, 10)), None, "time did not advance");
        assert_eq!(
            busy_pct((0, 10), (20, 20)),
            Some(0.0),
            "idle is clamped to the interval"
        );
    }

    #[test]
    fn an_unknown_load_is_not_ok_and_the_limit_is_inclusive() {
        assert!(load_ok(Some(LOAD_LIMIT_PCT), LOAD_LIMIT_PCT));
        assert!(!load_ok(Some(LOAD_LIMIT_PCT + 0.1), LOAD_LIMIT_PCT));
        assert!(!load_ok(None, LOAD_LIMIT_PCT));
        assert_eq!(LOAD_LIMIT_PCT, 10.0);
    }

    #[test]
    fn own_cpu_time_is_the_utime_and_stime_after_the_command_name() {
        // field 2 (comm) may hold spaces and parentheses: the fields count from the LAST ')'
        let line = "42 (a (b) c) S 1 2 3 4 5 6 7 8 9 10 111 22 0 0 20 0 1 0";
        assert_eq!(parse_self_stat(line), Some(133));
        assert_eq!(parse_self_stat("42 (x) S 1"), None, "too short");
        assert_eq!(parse_self_stat("no parenthesis"), None);
    }

    fn mk(idle: u64, total: u64, own: u64) -> Mark {
        Mark {
            sys: Some((idle, total)),
            own,
        }
    }

    #[test]
    fn the_load_during_a_run_leaves_out_this_process() {
        let t = MIN_TOTAL * 10; // ticks elapsed, long enough to be believed
                                // 40 % busy, three quarters of it this process: 10 % by others
        let busy = t * 4 / 10;
        let idle = t - busy;
        assert_eq!(
            other_busy(mk(0, 0, 0), mk(idle, t, busy * 3 / 4)),
            During::Pct(10.0)
        );
        // nothing but this process ran
        assert_eq!(other_busy(mk(0, 0, 0), mk(idle, t, busy)), During::Pct(0.0));
        // own time above the busy time (counter granularity) never goes negative
        assert_eq!(other_busy(mk(0, 0, 0), mk(t / 10, t, t)), During::Pct(0.0));
    }

    #[test]
    fn an_interval_the_counters_cannot_resolve_is_too_short_not_a_number_and_not_unknown() {
        assert_eq!(
            other_busy(mk(0, 5, 0), mk(0, 5, 0)),
            During::TooShort,
            "time did not advance"
        );
        assert_eq!(
            other_busy(mk(0, 0, 0), mk(10, MIN_TOTAL - 1, 0)),
            During::TooShort
        );
        assert_eq!(
            other_busy(Mark::default(), mk(1, 2, 0)),
            During::Unavailable,
            "no counters"
        );
    }

    #[test]
    fn a_live_mark_pair_gives_a_percentage_or_nothing_of_a_20_ms_interval() {
        let a = mark();
        std::thread::sleep(Duration::from_millis(20));
        match load_since(a) {
            During::Pct(l) => assert!((0.0..=100.0).contains(&l), "{l}"),
            During::TooShort | During::Unavailable => {}
        }
    }

    #[test]
    fn the_log_flags_runs_above_the_limit_and_invalidates_on_any_sample() {
        let log = LoadLog {
            before: Some(3.0),
            runs: vec![Some(5.0), Some(40.0), None],
            after: Some(4.0),
        };
        assert_eq!(log.flagged_runs(25.0), vec![1, 2]);
        assert_eq!(
            log.peak(),
            None,
            "one unknown sample makes the peak unknown"
        );
        assert!(!log.valid(25.0));
        let calm = LoadLog {
            runs: vec![Some(5.0); 3],
            ..log.clone()
        };
        assert_eq!(calm.peak(), Some(5.0));
        assert!(calm.valid(25.0) && !calm.valid(4.0));
        let after_busy = LoadLog {
            after: Some(60.0),
            ..calm
        };
        assert!(!after_busy.valid(25.0), "the sample after the run counts");
    }

    #[test]
    fn a_live_sample_is_a_percentage_or_unknown() {
        if let Some(l) = sample(Duration::from_millis(20)) {
            assert!((0.0..=100.0).contains(&l), "{l}");
        }
    }
}
