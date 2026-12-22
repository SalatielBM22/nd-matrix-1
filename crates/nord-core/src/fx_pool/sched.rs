//! Workers take the scheduling class of the thread they serve (Linux).
//!
//! The caller of [`super::FxPool::run`] spins until the claimed tasks are done. If it runs in a
//! real-time class and a worker does not, any busy thread can preempt that worker while the audio
//! thread waits for it (measured: [fx-worker-pool](../../../../docs/research/fx-worker-pool.md)
//! section 3). So each worker copies the caller's policy and priority onto itself before a task.
//! The calls are made on the worker, never on the audio thread.
//!
//! Needs the right to use real-time scheduling (`RLIMIT_RTPRIO` or `CAP_SYS_NICE`); without it the
//! worker stays as it was. Elsewhere this does nothing: Windows raises the workers when they start
//! (`nord-gui` `audio/priority.rs`), macOS is not handled.

#[cfg(target_os = "linux")]
mod imp {
    use std::cell::Cell;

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
}

pub(super) use imp::current_thread;

/// What a worker last copied, so it changes its class only when the caller's changes.
#[derive(Default)]
pub(super) struct Follower(Option<(i32, i32)>);

impl Follower {
    pub(super) fn follow(&mut self, caller: i32) {
        if let Some(class) = imp::class_of(caller) {
            // A refused change is remembered too: asking again would not help.
            if self.0 != Some(class) {
                imp::set_own_class(class);
                self.0 = Some(class);
            }
        }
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
                    follower.follow(caller);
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
}
