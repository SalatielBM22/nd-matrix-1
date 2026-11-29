//! [`apply_with`]: the policy applied to the calling thread, as a guard that reverts it.
use super::guard::{active, set_active, Key, Saved};
use super::*;

fn step(r: Result<Token, SchedError>, saved: &mut Option<Token>) -> Step {
    match r {
        Ok(t) => {
            *saved = Some(t);
            Step::Done
        }
        Err(SchedError::Unsupported) => Step::Skipped(SkipReason::Unsupported),
        Err(e) => Step::Failed(e),
    }
}

/// Apply `policy` to the calling thread through `backend`; dropping the guard reverts it.
///
/// Order: process class, MMCSS, thread priority, affinity (MMCSS before the priority because
/// it manages priority itself: ASSUMED, so the priority is set last and read back by the
/// backend). When the plan is [`NoPin::TooFewLogical`] the class, MMCSS and priority are
/// skipped: too many time-critical spinning threads would starve the machine.
///
/// A second call on a thread that holds a guard for the same policy and role returns an inert
/// guard (`already`), calling nothing. A different policy or role is [`SchedError::Busy`]: drop
/// the first guard before applying another.
///
/// `Err` only for a malformed policy, a role without a slot, or `Busy`. A failing system call
/// is reported in its step, the other steps still run, and the guard reverts the ones that
/// succeeded (scheduling is best effort).
pub fn apply_with<B: SchedBackend>(
    backend: B,
    policy: &RtPolicy,
    role: ThreadRole,
) -> Result<RtGuard<B>, SchedError> {
    if policy.mmcss_task == Some("") {
        return Err(SchedError::InvalidPolicy("empty MMCSS task name"));
    }
    let cpu = match role {
        ThreadRole::Core(i) => policy.affinity.cpu_for_core(i)?,
        ThreadRole::Coordinator => policy.affinity.cpu_for_coordinator(),
    };
    let key = Key {
        class: policy.class,
        priority: policy.priority,
        mmcss: policy.mmcss_task,
        cpu,
        mode: policy.affinity.mode(),
    };
    match active() {
        Some((k, prev)) if k == key => {
            return Ok(RtGuard::new(
                backend,
                Applied {
                    already: true,
                    ..prev
                },
                None,
            ));
        }
        Some(_) => return Err(SchedError::Busy),
        None => {}
    }
    let mut saved = Saved::default();
    let withheld = match policy.affinity {
        AffinityPlan::Unpinned(why @ NoPin::TooFewLogical { .. }) => {
            Some(Step::Skipped(SkipReason::NoPin(why)))
        }
        _ => None,
    };
    let not_requested = Step::Skipped(SkipReason::NotRequested);
    let class = match (withheld, policy.class) {
        (Some(w), _) => w,
        (None, PriorityClass::Normal) => not_requested,
        (None, c) => step(backend.set_priority_class(c), &mut saved.class),
    };
    let mmcss = match (withheld, policy.mmcss_task) {
        (Some(w), _) => w,
        (None, None) => not_requested,
        (None, Some(task)) => step(backend.join_mmcss(task), &mut saved.mmcss),
    };
    let priority = match (withheld, policy.priority) {
        (Some(w), _) => w,
        (None, ThreadPriority::Normal) => not_requested,
        (None, p) => step(backend.set_thread_priority(p), &mut saved.priority),
    };
    let affinity = match (cpu, policy.affinity.mode(), &policy.affinity) {
        (Some(c), Some(mode), _) => {
            let mut prev = None;
            let s = step(backend.pin_current_thread(c, mode), &mut prev);
            saved.pin = prev.map(|t| (mode, t));
            s
        }
        (_, _, AffinityPlan::Unpinned(why)) => Step::Skipped(SkipReason::NoPin(*why)),
        _ => not_requested,
    };
    let applied = Applied {
        class,
        priority,
        mmcss,
        affinity,
        cpu: (affinity == Step::Done).then_some(cpu).flatten(),
        already: false,
    };
    set_active(key, applied);
    Ok(RtGuard::new(backend, applied, Some(saved)))
}

/// [`apply_with`] on this platform's backend.
pub fn apply_to_current_thread(
    policy: &RtPolicy,
    role: ThreadRole,
) -> Result<RtGuard<DefaultBackend>, SchedError> {
    apply_with(default_backend(), policy, role)
}

/// Call site helper: does nothing (`Ok(None)`) unless `NS4_RT_SCHED=1`.
pub fn apply_if_enabled(
    policy: &RtPolicy,
    role: ThreadRole,
) -> Result<Option<RtGuard<DefaultBackend>>, SchedError> {
    if rt_sched_enabled() {
        apply_to_current_thread(policy, role).map(Some)
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{Call, FakeBackend, MMCSS_HANDLE, PREV_CLASS, PREV_MASK, PREV_PRIORITY};
    use super::*;
    use crate::runner::pass::PassConfig;
    use crate::runner::pass_sched::{run_ticks_with, Engine, PassJob};

    fn pinned(cores: usize) -> RtPolicy {
        RtPolicy::audio(plan_affinity(
            8,
            cores,
            true,
            RESERVED_LOGICAL,
            false,
            PinMode::Hard,
        ))
    }

    #[test]
    fn full_policy_calls_everything_once_and_drop_reverts_it() {
        let b = FakeBackend::default();
        let g = apply_with(&b, &pinned(4), ThreadRole::Core(1)).unwrap();
        assert!(g.ok() && !g.already);
        assert_eq!(g.cpu, Some(4));
        let set = vec![
            Call::Class(PriorityClass::High),
            Call::Mmcss("Pro Audio".into()),
            Call::Priority(ThreadPriority::TimeCritical),
            Call::Pin(4, PinMode::Hard),
        ];
        assert_eq!(b.calls(), set);
        drop(g);
        let all = b.calls();
        assert_eq!(
            all[4..],
            [
                Call::Unpin(PinMode::Hard, PREV_MASK),
                Call::LeaveMmcss(MMCSS_HANDLE),
                Call::RestorePriority(PREV_PRIORITY),
                Call::RestoreClass(PREV_CLASS),
            ]
        );
    }

    #[test]
    fn coordinator_gets_its_own_slot_first() {
        let b = FakeBackend::default();
        let g = apply_with(&b, &pinned(4), ThreadRole::Coordinator).unwrap();
        assert_eq!(g.cpu, Some(2));
    }

    #[test]
    fn applying_twice_is_idempotent_and_only_the_first_guard_reverts() {
        let b = FakeBackend::default();
        let p = pinned(2);
        let first = apply_with(&b, &p, ThreadRole::Core(0)).unwrap();
        let n = b.calls().len();
        let second = apply_with(&b, &p, ThreadRole::Core(0)).unwrap();
        assert_eq!(b.calls().len(), n, "second apply must not call the OS");
        assert!(second.already);
        assert_eq!(
            Applied {
                already: false,
                ..*second.applied()
            },
            *first.applied()
        );
        drop(second);
        assert_eq!(b.calls().len(), n, "an inert guard reverts nothing");
        drop(first);
        assert_eq!(b.calls().len(), n + 4);
    }

    #[test]
    fn a_different_policy_is_busy_until_the_guard_drops_then_everything_is_applied_again() {
        let b = FakeBackend::default();
        let g = apply_with(&b, &pinned(2), ThreadRole::Core(0)).unwrap();
        assert!(matches!(
            apply_with(&b, &pinned(2), ThreadRole::Core(1)),
            Err(SchedError::Busy)
        ));
        drop(g);
        let g = apply_with(&b, &pinned(2), ThreadRole::Core(1)).unwrap();
        assert!(!g.already);
        assert_eq!(g.mmcss, Step::Done, "MMCSS joined again after the leave");
    }

    #[test]
    fn noop_backend_skips_every_step() {
        let g = apply_with(NoopBackend, &pinned(2), ThreadRole::Core(0)).unwrap();
        assert!(g.ok());
        for s in [g.class, g.priority, g.mmcss, g.affinity] {
            assert_eq!(s, Step::Skipped(SkipReason::Unsupported));
        }
        assert_eq!(g.cpu, None);
    }

    #[test]
    fn off_policy_makes_no_call() {
        let b = FakeBackend::default();
        let g = apply_with(&b, &RtPolicy::off(), ThreadRole::Core(0)).unwrap();
        assert_eq!(
            g.affinity,
            Step::Skipped(SkipReason::NoPin(NoPin::Disabled))
        );
        drop(g);
        assert!(b.calls().is_empty());
    }

    /// B1: with too few logical processors nothing is raised, so time-critical spinning
    /// threads cannot starve the machine.
    #[test]
    fn too_few_logical_processors_raise_nothing() {
        let b = FakeBackend::default();
        let p = RtPolicy::audio(plan_affinity(8, 8, true, 2, false, PinMode::Hard));
        let g = apply_with(&b, &p, ThreadRole::Core(5)).unwrap();
        let why = SkipReason::NoPin(NoPin::TooFewLogical {
            logical: 8,
            needed: 9,
            reserved: 2,
        });
        for s in [g.class, g.priority, g.mmcss, g.affinity] {
            assert_eq!(s, Step::Skipped(why));
        }
        drop(g);
        assert!(b.calls().is_empty(), "no call at all: {:?}", b.calls());
    }

    #[test]
    fn error_paths() {
        let b = FakeBackend::default();
        assert!(matches!(
            apply_with(&b, &pinned(2), ThreadRole::Core(7)),
            Err(SchedError::NoSlot { core: 7 })
        ));
        let mut p = pinned(2);
        p.mmcss_task = Some("");
        assert!(matches!(
            apply_with(&b, &p, ThreadRole::Core(0)),
            Err(SchedError::InvalidPolicy(_))
        ));
        assert!(b.calls().is_empty());
        // OS failure: reported, the other steps still run, the guard reverts what succeeded
        let b = FakeBackend::failing("SetThreadPriority", 5);
        let g = apply_with(&b, &pinned(2), ThreadRole::Core(0)).unwrap();
        assert_eq!(
            g.priority,
            Step::Failed(SchedError::Os {
                call: "SetThreadPriority",
                code: 5
            })
        );
        assert!(!g.ok());
        assert_eq!(
            (g.class, g.mmcss, g.affinity),
            (Step::Done, Step::Done, Step::Done)
        );
        drop(g);
        let calls = b.calls();
        assert!(calls.contains(&Call::RestoreClass(PREV_CLASS)));
        assert!(
            !calls.iter().any(|c| matches!(c, Call::RestorePriority(_))),
            "the failed priority is not restored"
        );
        assert!(SchedError::Os { call: "x", code: 1 }
            .to_string()
            .contains("error 1"));
        assert!(SchedError::Busy.to_string().contains("another"));
    }

    fn jobs() -> Vec<PassJob> {
        (0..3)
            .map(|i| {
                let core = crate::core::support::core_with(&[0x0001, 0x0001, 0x0001, 0x0001]);
                PassJob {
                    name: format!("c{i}"),
                    core,
                    cfg: PassConfig {
                        trigger: 0xB_00E2,
                        idle_pc: 0x12_0000,
                        max_steps: 1000,
                        irq: None,
                    },
                    msgs: Vec::new(),
                    msg_base: 0,
                    ping_pong: None,
                    fx: None,
                    isr: None,
                    engine: Engine::Interp,
                }
            })
            .collect()
    }

    /// Scheduling changes timing, never output: the real threaded scheduler, run on a thread
    /// that holds a policy guard (the coordinator of `run_ticks_with` is the calling thread),
    /// ends every core in the same state as a run without one. The workers are not wrapped yet
    /// (integration is a follow-up); the structural point is that nothing here can reach a core.
    #[test]
    fn policy_never_changes_results() {
        let run = |with_policy: bool| {
            let b = FakeBackend::default();
            let _g =
                with_policy.then(|| apply_with(&b, &pinned(3), ThreadRole::Coordinator).unwrap());
            let r = run_ticks_with(jobs(), 1, 4, |job, _| job.run_pass()).unwrap();
            assert_eq!(b.calls().is_empty(), !with_policy);
            r
        };
        let (off, on) = (run(false), run(true));
        assert_eq!(off.cores.len(), on.cores.len());
        for (a, b) in off.cores.iter().zip(&on.cores) {
            assert_eq!((&a.name, &a.steps), (&b.name, &b.steps));
        }
        for (a, b) in off.jobs.iter().zip(&on.jobs) {
            assert!(a.core.state_mismatch(&b.core).is_none(), "{}", a.name);
        }
    }
}
