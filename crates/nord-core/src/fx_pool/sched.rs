//! Workers take the scheduling class of the thread they serve (Linux).
//!
//! The caller of [`super::FxPool::run`] spins until the claimed tasks are done. If it runs in a
//! real-time class and a worker does not, any busy thread can preempt that worker while the audio
//! thread waits for it (measured: [fx-worker-pool](../../../../docs/research/fx-worker-pool.md)
//! section 3). So each worker copies the caller's policy and priority onto itself before a task.
//! The calls are made on the worker, never on the audio thread.
//!
//! Needs the right to use real-time scheduling (`RLIMIT_RTPRIO` or `CAP_SYS_NICE`). A worker that
//! is refused the class of a real-time caller (the `rtkit` case) claims no task, so the caller
//! runs them all itself: one core, and no wait on a lower class. Elsewhere this does nothing: Windows raises the workers when they start
//! (`nord-gui` `audio/priority.rs`), macOS is not handled.

#[cfg(target_os = "linux")]
mod imp {
    use std::cell::Cell;

    /// Whether `policy` (possibly with the reset-on-fork flag) preempts normal threads.
    pub fn is_real_time(policy: i32) -> bool {
        matches!(
            policy & !libc::SCHED_RESET_ON_FORK,
            libc::SCHED_FIFO | libc::SCHED_RR | libc::SCHED_DEADLINE
        )
    }

    /// Kernel id of the calling thread; one system call the first time on each thread.
    pub fn current_thread() -> i32 {
        thread_local! {
            static TID: Cell<i32> = const { Cell::new(0) };
        }
        TID.with(|tid| {
            if tid.get() == 0 {
                // SAFETY: takes no argument and cannot fail.
                tid.set(unsafe { libc::syscall(libc::SYS_gettid) } as i32);
            }
            tid.get()
        })
    }

    /// Policy and real-time priority of thread `tid`; `None` if it is gone.
    pub fn class_of(tid: i32) -> Option<(i32, i32)> {
        let mut param = libc::sched_param { sched_priority: 0 };
        // SAFETY: both calls only read the thread's scheduling; `param` is a live local.
        unsafe {
            let policy = libc::sched_getscheduler(tid);
            (policy >= 0 && libc::sched_getparam(tid, &mut param) == 0)
                .then_some((policy, param.sched_priority))
        }
    }

    pub fn set_own_class((policy, priority): (i32, i32)) -> bool {
        let param = libc::sched_param {
            sched_priority: priority,
        };
        // SAFETY: `0` is the calling thread; `param` is a live local.
        unsafe { libc::sched_setscheduler(0, policy, &param) == 0 }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    pub fn current_thread() -> i32 {
        0
    }
    pub fn class_of(_tid: i32) -> Option<(i32, i32)> {
        None
    }
    pub fn set_own_class(_class: (i32, i32)) -> bool {
        false
    }
    pub fn is_real_time(_policy: i32) -> bool {
        false
    }
}

pub(super) use imp::current_thread;

/// What a worker last copied, so it changes its class only when the caller's changes. The two
/// system calls are fields so a test can stand in a host that refuses.
pub(super) struct Follower {
    applied: Option<(i32, i32)>,
    read: fn(i32) -> Option<(i32, i32)>,
    set: fn((i32, i32)) -> bool,
}

impl Default for Follower {
    fn default() -> Self {
        Self::new(imp::class_of, imp::set_own_class)
    }
}

impl Follower {
    pub(super) fn new(read: fn(i32) -> Option<(i32, i32)>, set: fn((i32, i32)) -> bool) -> Self {
        Self {
            applied: None,
            read,
            set,
        }
    }

    /// Takes the class of thread `caller`. `false`: the caller is real-time and the worker could
    /// not follow, so it must not claim a task. Asked again before every claim, so a right that
    /// is granted or a caller that drops out of real time brings the worker back.
    pub(super) fn follow(&mut self, caller: i32) -> bool {
        let Some(class) = (self.read)(caller) else {
            return true;
        };
        if self.applied != Some(class) {
            if (self.set)(class) {
                self.applied = Some(class);
            } else {
                return !imp::is_real_time(class.0);
            }
        }
        true
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_follower_takes_the_class_of_a_real_time_caller_and_leaves_it_again() {
        // A thread of its own, so no other test inherits the class.
        std::thread::spawn(|| {
            let fifo = (libc::SCHED_FIFO, 5);
            if !imp::set_own_class(fifo) {
                return; // no right to real-time scheduling on this host
            }
            let caller = current_thread();
            let (tx, rx) = std::sync::mpsc::channel();
            let (step_tx, step_rx) = std::sync::mpsc::channel::<()>();
            let worker = std::thread::spawn(move || {
                imp::set_own_class((libc::SCHED_OTHER, 0));
                let mut follower = Follower::default();
                while step_rx.recv().is_ok() {
                    assert!(follower.follow(caller));
                    tx.send(imp::class_of(current_thread())).unwrap();
                }
            });
            step_tx.send(()).unwrap();
            assert_eq!(rx.recv().unwrap(), Some(fifo));
            assert!(imp::set_own_class((libc::SCHED_OTHER, 0)));
            step_tx.send(()).unwrap();
            assert_eq!(rx.recv().unwrap(), Some((libc::SCHED_OTHER, 0)));
            drop(step_tx);
            worker.join().unwrap();
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_refused_real_time_class_keeps_the_worker_off_the_tasks() {
        fn rtkit(_: i32) -> Option<(i32, i32)> {
            Some((libc::SCHED_RR | libc::SCHED_RESET_ON_FORK, 20))
        }
        fn normal(_: i32) -> Option<(i32, i32)> {
            Some((libc::SCHED_OTHER, 0))
        }
        fn refuse(_: (i32, i32)) -> bool {
            false
        }
        let mut follower = Follower::new(rtkit, refuse);
        assert!(!follower.follow(1));
        assert!(!follower.follow(1), "refused again, not taken as done");
        assert!(
            Follower::new(normal, refuse).follow(1),
            "a refused change between normal classes does not matter"
        );
    }
}
