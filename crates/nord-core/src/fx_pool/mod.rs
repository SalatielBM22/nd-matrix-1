//! Worker threads that run the independent jobs of a block, the layers and then their FX chains, on
//! several cores (issues #691, #654).
//!
//! Spec: `docs/specs/fx-worker-pool.md`
//!
//! [`FxPool::run`] is made for the audio thread: it takes no lock, allocates nothing and never
//! blocks on another thread. The caller and the workers claim tasks from one atomic word, so a
//! worker that is slow to wake only means that the caller runs more of the tasks itself. The one
//! wait left is a spin until the tasks a worker already claimed are done. Waking a parked worker
//! is `Thread::unpark`, which signals and returns.

mod sched;

use crate::flush_denormals::FlushDenormals;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};

/// Most workers a pool starts: with the caller that is one thread per two of the seven chains.
pub const MAX_WORKERS: usize = 3;
/// Spins of the caller before it starts to yield its time slice between polls.
/// ASSUMED: about 20 to 100 us of `spin_loop`, longer than one chain of a 128 frame block takes
/// to finish. Only affects timing, never the output.
const SPINS_BEFORE_YIELD: u32 = 1 << 12;

/// The claim word: `epoch << 32 | len << 16 | next`. A successful compare-and-swap on it proves
/// that the job it was read from is still the running one.
const fn ticket(epoch: u64, len: usize, next: usize) -> u64 {
    (epoch << 32) | ((len as u64) << 16) | next as u64
}

const fn len_of(t: u64) -> usize {
    ((t >> 16) & 0xffff) as usize
}

const fn next_of(t: u64) -> usize {
    (t & 0xffff) as usize
}

/// Runs task `index` of the job behind the type erased pointer.
type Thunk = unsafe fn(*mut (), usize);

struct Shared {
    ticket: AtomicU64,
    /// The running job: a `*const Job<T>` on the caller's stack.
    job: AtomicPtr<()>,
    thunk: AtomicPtr<()>,
    /// The job runs with flush-to-zero (the caller's float mode, so the bits match).
    flush: AtomicBool,
    /// Thread of the running job's caller, whose scheduling class the workers copy (`sched.rs`).
    caller: AtomicI32,
    done: AtomicUsize,
    panicked: AtomicBool,
    /// Held by the one engine that is using the workers.
    busy: AtomicBool,
    stop: AtomicBool,
}

impl Shared {
    /// Claims and runs tasks until none is left; a worker passes its `follower`.
    fn work(&self, mut follower: Option<&mut sched::Follower>) {
        let mut t = self.ticket.load(Ordering::Acquire);
        while next_of(t) < len_of(t) {
            if let Some(f) = follower.as_deref_mut() {
                // Before the claim: a claimed task makes the caller wait for this thread.
                if !f.follow(self.caller.load(Ordering::Relaxed)) {
                    return;
                }
            }
            match self
                .ticket
                .compare_exchange_weak(t, t + 1, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => {
                    self.run_claimed(next_of(t));
                    t = self.ticket.load(Ordering::Acquire);
                }
                Err(now) => t = now,
            }
        }
    }

    fn run_claimed(&self, index: usize) {
        let job = self.job.load(Ordering::Relaxed);
        let thunk = self.thunk.load(Ordering::Relaxed);
        let _flush = self
            .flush
            .load(Ordering::Relaxed)
            .then(FlushDenormals::enable);
        // SAFETY: the claim succeeded, so the job is the running one. `FxPool::run` published
        // `job` and `thunk` before the ticket (release/acquire) and does not return before
        // `done` counts this task, so both stay valid; `index < len` and each index is claimed
        // once, so the task has exclusive access to its element.
        let thunk = unsafe { std::mem::transmute::<*mut (), Thunk>(thunk) };
        let run = || unsafe { thunk(job, index) };
        if catch_unwind(AssertUnwindSafe(run)).is_err() {
            self.panicked.store(true, Ordering::Relaxed);
        }
        self.done.fetch_add(1, Ordering::Release);
    }
}

struct Job<T> {
    tasks: *mut T,
    f: fn(&mut T),
}

/// # Safety
/// `job` points to a live `Job<T>` whose `tasks` has more than `index` elements, and no other
/// thread touches element `index`.
unsafe fn run_one<T>(job: *mut (), index: usize) {
    let job = unsafe { &*(job as *const Job<T>) };
    (job.f)(unsafe { &mut *job.tasks.add(index) });
}

/// Environment variable that turns the workers on, in the standalone app and in the plugin.
pub const ENV: &str = "NS4_FX_WORKERS";

/// Whether an unset [`ENV`] means `auto`: only where a worker can take the audio thread's
/// priority (Windows: raised like the callback; Linux: `sched.rs`). Not on macOS.
/// EMPIRICAL: Linux, 4 vCPU, `ns4 bench --fx-workers` (`docs/research/fx-worker-pool.md`
/// section 5). ASSUMED for Windows, which is not measured; `--audio-probe` runs there would
/// confirm it (`bench` does not raise its workers).
pub const ON_BY_DEFAULT: bool = cfg!(any(target_os = "windows", target_os = "linux"));

/// Workers for the value of [`ENV`]: `auto`, or a number capped by [`workers_for`]. Unset is
/// `auto` when `on_by_default` and none otherwise; anything else is none.
pub fn workers_from_setting(value: Option<&str>, cores: usize, on_by_default: bool) -> usize {
    match value.map(str::trim) {
        None if on_by_default => workers_for(cores),
        Some("auto") => workers_for(cores),
        Some(n) => n.parse().unwrap_or(0).min(workers_for(cores)),
        None => 0,
    }
}

/// A fixed set of parked worker threads. Create and drop it off the audio thread.
pub struct FxPool {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

impl std::fmt::Debug for FxPool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FxPool({} workers)", self.workers.len())
    }
}

/// Workers for a host with `cores` logical cores: one core stays for the caller.
pub fn workers_for(cores: usize) -> usize {
    cores.saturating_sub(1).min(MAX_WORKERS)
}

impl FxPool {
    /// Starts `workers` threads (at most [`MAX_WORKERS`]); `on_start` runs first on each, for
    /// example to raise its priority. `None` if `workers` is zero or a thread cannot start:
    /// the caller then stays on one core.
    pub fn new(workers: usize, on_start: fn()) -> Option<Self> {
        Self::with_follower(workers, on_start, sched::Follower::default)
    }

    fn with_follower(
        workers: usize,
        on_start: fn(),
        follower: fn() -> sched::Follower,
    ) -> Option<Self> {
        let shared = Arc::new(Shared {
            ticket: AtomicU64::new(0),
            job: AtomicPtr::new(std::ptr::null_mut()),
            thunk: AtomicPtr::new(std::ptr::null_mut()),
            flush: AtomicBool::new(false),
            caller: AtomicI32::new(0),
            done: AtomicUsize::new(0),
            panicked: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        let mut pool = Self {
            shared,
            workers: Vec::with_capacity(workers.min(MAX_WORKERS)),
        };
        for i in 0..workers.min(MAX_WORKERS) {
            let shared = Arc::clone(&pool.shared);
            let handle = thread::Builder::new()
                .name(format!("ns4-fx-{i}"))
                .spawn(move || {
                    on_start();
                    let mut follower = follower();
                    while !shared.stop.load(Ordering::Acquire) {
                        shared.work(Some(&mut follower));
                        // An unpark that came since the last claim makes this return at once.
                        thread::park();
                    }
                })
                .ok()?;
            pool.workers.push(handle);
        }
        (!pool.workers.is_empty()).then_some(pool)
    }

    /// The shared pool that [`ENV`] asks for ([`ON_BY_DEFAULT`] when unset), `None` for one core.
    /// Off the audio thread only, like [`Self::shared`].
    pub fn from_env(on_start: fn()) -> Option<Arc<Self>> {
        let cores = thread::available_parallelism().map_or(1, |n| n.get());
        let value = std::env::var(ENV).ok();
        let workers = workers_from_setting(value.as_deref(), cores, ON_BY_DEFAULT);
        Self::shared(workers, on_start)
    }

    /// The pool of this process, shared by every engine (several plugin instances in one host use
    /// one set of workers). Started on first use, joined when the last owner drops it, so a host
    /// can unload the plugin. Takes a lock and may start threads: never call it on the audio
    /// thread. `None` on a single core host.
    pub fn shared(workers: usize, on_start: fn()) -> Option<Arc<Self>> {
        static SHARED: Mutex<Weak<FxPool>> = Mutex::new(Weak::new());
        let mut slot = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pool) = slot.upgrade() {
            return Some(pool);
        }
        let pool = Arc::new(Self::new(workers, on_start)?);
        *slot = Arc::downgrade(&pool);
        Some(pool)
    }

    /// Number of worker threads.
    pub fn workers(&self) -> usize {
        self.workers.len()
    }

    /// Calls `f` once on every element of `tasks`, on this thread and the workers, and returns
    /// when all calls are done. Returns `false` without touching `tasks` when another engine is
    /// using the workers: the caller then runs the tasks itself. Real-time safe.
    ///
    /// The order of the calls is not defined, so `f` must only touch its own element.
    ///
    /// # Panics
    /// When `f` panicked on any thread, after all claimed tasks have ended.
    #[must_use = "on `false` the tasks have not run"]
    pub fn run<T: Send>(&self, tasks: &mut [T], f: fn(&mut T)) -> bool {
        let s = &*self.shared;
        if s.busy.swap(true, Ordering::Acquire) {
            return false;
        }
        debug_assert!(tasks.len() <= 0xffff);
        let len = tasks.len().min(0xffff);
        let job = Job {
            tasks: tasks.as_mut_ptr(),
            f,
        };
        s.job
            .store(&job as *const Job<T> as *mut (), Ordering::Relaxed);
        s.thunk
            .store(run_one::<T> as Thunk as *mut (), Ordering::Relaxed);
        s.flush
            .store(FlushDenormals::is_active(), Ordering::Relaxed);
        s.caller.store(sched::current_thread(), Ordering::Relaxed);
        s.done.store(0, Ordering::Relaxed);
        let epoch = (s.ticket.load(Ordering::Relaxed) >> 32).wrapping_add(1) & 0xffff_ffff;
        s.ticket.store(ticket(epoch, len, 0), Ordering::Release);
        for w in self.workers.iter().take(len.saturating_sub(1)) {
            w.thread().unpark();
        }
        s.work(None);
        let mut spins = 0u32;
        while s.done.load(Ordering::Acquire) < len {
            if spins < SPINS_BEFORE_YIELD {
                spins += 1;
                std::hint::spin_loop();
            } else {
                thread::yield_now();
            }
        }
        let panicked = s.panicked.swap(false, Ordering::Relaxed);
        s.busy.store(false, Ordering::Release);
        assert!(!panicked, "an FX worker task panicked");
        true
    }
}

impl Drop for FxPool {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        for w in self.workers.drain(..) {
            w.thread().unpark();
            // A worker only panics inside a task, which is caught.
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> FxPool {
        FxPool::new(MAX_WORKERS, || {}).expect("threads start")
    }

    fn bump(v: &mut (usize, u32)) {
        v.1 += v.0 as u32 + 1;
    }

    #[test]
    fn every_task_runs_exactly_once_per_job() {
        let pool = pool();
        let mut tasks: Vec<(usize, u32)> = (0..7).map(|i| (i, 0)).collect();
        for _ in 0..20_000 {
            assert!(pool.run(&mut tasks, bump));
        }
        for (i, n) in tasks {
            assert_eq!(n, 20_000 * (i as u32 + 1));
        }
    }

    #[test]
    fn an_empty_and_a_single_task_job_return() {
        let pool = pool();
        assert!(pool.run(&mut [], bump));
        let mut one = [(2, 0)];
        assert!(pool.run(&mut one, bump));
        assert_eq!(one[0].1, 3);
    }

    #[test]
    fn a_busy_pool_hands_the_tasks_back() {
        let pool = pool();
        pool.shared.busy.store(true, Ordering::Release);
        let mut one = [(0, 0)];
        assert!(!pool.run(&mut one, bump));
        assert_eq!(one[0].1, 0);
        pool.shared.busy.store(false, Ordering::Release);
        assert!(pool.run(&mut one, bump));
    }

    #[test]
    fn workers_refused_a_real_time_class_leave_every_task_to_the_caller() {
        fn real_time(_: i32) -> Option<(i32, i32)> {
            Some((1, 10)) // SCHED_FIFO
        }
        fn refuse(_: (i32, i32)) -> bool {
            false
        }
        fn note(t: &mut Option<thread::ThreadId>) {
            thread::sleep(std::time::Duration::from_micros(200));
            *t = Some(thread::current().id());
        }
        let pool = FxPool::with_follower(
            MAX_WORKERS,
            || {},
            || sched::Follower::new(real_time, refuse),
        )
        .expect("threads start");
        for _ in 0..50 {
            let mut ran_on = [None; 7];
            assert!(pool.run(&mut ran_on, note));
            if cfg!(target_os = "linux") {
                assert_eq!(ran_on, [Some(thread::current().id()); 7]);
            }
        }
    }

    #[test]
    fn workers_render_with_the_callers_float_mode() {
        fn halve(v: &mut f32) {
            *v *= std::hint::black_box(0.5);
        }
        let pool = pool();
        let run = || {
            let mut tasks = [f32::MIN_POSITIVE; 64];
            assert!(pool.run(&mut tasks, halve));
            tasks
        };
        assert!(run().iter().all(|&x| x > 0.0));
        if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
            let _flush = FlushDenormals::enable();
            for _ in 0..100 {
                assert_eq!(run(), [0.0; 64]);
            }
        }
    }

    #[test]
    fn a_panicking_task_reaches_the_caller_and_the_pool_stays_usable() {
        fn boom(v: &mut u32) {
            assert!(*v != 3, "boom");
        }
        let pool = pool();
        let mut tasks = [0, 1, 2, 3, 4];
        assert!(catch_unwind(AssertUnwindSafe(|| pool.run(&mut tasks, boom))).is_err());
        // The pool was released before the panic was passed on.
        assert!(pool.run(&mut [0u32], boom));
    }

    #[test]
    fn the_shared_pool_is_one_per_process_and_sized_by_the_cores() {
        assert_eq!(workers_for(1), 0);
        assert_eq!(workers_for(2), 1);
        assert_eq!(workers_for(64), MAX_WORKERS);
        assert!(FxPool::new(0, || {}).is_none());
        assert!(FxPool::shared(0, || {}).is_none());
        let a = FxPool::shared(1, || {}).expect("threads start");
        let b = FxPool::shared(3, || {}).expect("same pool");
        assert!(Arc::ptr_eq(&a, &b));
    }

    #[test]
    fn the_setting_picks_the_workers() {
        let set = |v, cores| workers_from_setting(Some(v), cores, true);
        assert_eq!(set("off", 8), 0);
        assert_eq!(set("0", 8), 0);
        assert_eq!(set("", 8), 0);
        assert_eq!(set("2", 8), 2);
        assert_eq!(set("9", 8), MAX_WORKERS);
        assert_eq!(set(" auto ", 2), 1);
        assert_eq!(workers_from_setting(Some("auto"), 1, false), 0);
    }

    #[test]
    fn an_unset_value_follows_the_platform_default() {
        assert_eq!(workers_from_setting(None, 8, true), MAX_WORKERS);
        assert_eq!(workers_from_setting(None, 1, true), 0);
        assert_eq!(workers_from_setting(None, 8, false), 0);
        assert_eq!(
            ON_BY_DEFAULT,
            cfg!(any(target_os = "windows", target_os = "linux"))
        );
    }
}
