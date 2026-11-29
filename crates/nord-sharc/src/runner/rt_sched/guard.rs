//! The RAII guard of an applied policy and the per-thread record that makes applying twice a
//! no-op.
use super::{Applied, PinMode, SchedBackend, Token};
use std::cell::RefCell;
use std::marker::PhantomData;
use std::ops::Deref;

/// What a guard has to put back, by the token each setter returned.
#[derive(Debug, Default)]
pub(super) struct Saved {
    pub class: Option<Token>,
    pub priority: Option<Token>,
    pub mmcss: Option<Token>,
    pub pin: Option<(PinMode, Token)>,
}

/// The parts of a policy and role that decide what is applied to a thread.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Key {
    pub class: super::PriorityClass,
    pub priority: super::ThreadPriority,
    pub mmcss: Option<&'static str>,
    pub cpu: Option<usize>,
    pub mode: Option<PinMode>,
}

thread_local! {
    static ACTIVE: RefCell<Option<(Key, Applied)>> = const { RefCell::new(None) };
}

/// The policy the calling thread holds a guard for, if any.
pub(super) fn active() -> Option<(Key, Applied)> {
    ACTIVE.with(|a| a.borrow().clone())
}

pub(super) fn set_active(key: Key, applied: Applied) {
    ACTIVE.with(|a| *a.borrow_mut() = Some((key, applied)));
}

/// Real-time settings applied to the calling thread; dropping it reverts them (affinity, MMCSS,
/// thread priority, and the process class when the last guard of the process goes).
///
/// Not `Send`: the settings belong to the thread that applied them, so the guard must drop there.
/// An inert guard (`applied().already`) came from a repeated call and reverts nothing; the first
/// guard of the thread owns the revert.
#[must_use = "dropping the guard reverts the policy at once"]
pub struct RtGuard<B: SchedBackend> {
    backend: B,
    applied: Applied,
    saved: Option<Saved>,
    _thread: PhantomData<*const ()>,
}

impl<B: SchedBackend> RtGuard<B> {
    pub(super) fn new(backend: B, applied: Applied, saved: Option<Saved>) -> Self {
        Self {
            backend,
            applied,
            saved,
            _thread: PhantomData,
        }
    }

    /// What was applied, step by step.
    pub fn applied(&self) -> &Applied {
        &self.applied
    }
}

impl<B: SchedBackend> Deref for RtGuard<B> {
    type Target = Applied;
    fn deref(&self) -> &Applied {
        &self.applied
    }
}

impl<B: SchedBackend> Drop for RtGuard<B> {
    /// Reverts in the reverse order of [`super::apply_with`]. A failing revert cannot be
    /// reported from here and is ignored.
    fn drop(&mut self) {
        let Some(s) = self.saved.take() else { return };
        if let Some((mode, t)) = s.pin {
            self.backend.unpin_current_thread(mode, t);
        }
        if let Some(h) = s.mmcss {
            self.backend.leave_mmcss(h);
        }
        if let Some(t) = s.priority {
            self.backend.restore_thread_priority(t);
        }
        if let Some(t) = s.class {
            self.backend.restore_priority_class(t);
        }
        ACTIVE.with(|a| *a.borrow_mut() = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::rt_sched::fake::{Call, FakeBackend};
    use crate::runner::rt_sched::{PriorityClass, Step, ThreadPriority};

    fn applied() -> Applied {
        Applied {
            class: Step::Done,
            priority: Step::Done,
            mmcss: Step::Done,
            affinity: Step::Done,
            cpu: Some(3),
            already: false,
        }
    }

    #[test]
    fn drop_reverts_in_reverse_order_and_clears_the_thread_record() {
        let b = FakeBackend::default();
        let key = Key {
            class: PriorityClass::High,
            priority: ThreadPriority::TimeCritical,
            mmcss: None,
            cpu: Some(3),
            mode: Some(PinMode::Hard),
        };
        set_active(key, applied());
        assert!(active().is_some());
        let saved = Saved {
            class: Some(1),
            priority: Some(2),
            mmcss: Some(3),
            pin: Some((PinMode::Hard, 4)),
        };
        let g = RtGuard::new(&b, applied(), Some(saved));
        assert_eq!(g.cpu, Some(3));
        assert!(b.calls().is_empty());
        drop(g);
        assert_eq!(
            b.calls(),
            vec![
                Call::Unpin(PinMode::Hard, 4),
                Call::LeaveMmcss(3),
                Call::RestorePriority(2),
                Call::RestoreClass(1)
            ]
        );
        assert!(active().is_none());
    }

    #[test]
    fn an_inert_guard_reverts_nothing() {
        let b = FakeBackend::default();
        drop(RtGuard::new(&b, applied(), None));
        assert!(b.calls().is_empty());
    }
}
