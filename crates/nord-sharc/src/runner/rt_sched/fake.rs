//! Recording backend for the unit tests: logs every call, can fail one named call.
use super::{PinMode, PriorityClass, SchedBackend, SchedError, ThreadPriority, Token};
use std::cell::RefCell;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Class(PriorityClass),
    Priority(ThreadPriority),
    Mmcss(String),
    Pin(usize, PinMode),
    RestoreClass(Token),
    RestorePriority(Token),
    LeaveMmcss(Token),
    Unpin(PinMode, Token),
}

/// Tokens the fake hands out: the "previous" values a real backend would report.
pub const PREV_CLASS: Token = 0x20;
pub const PREV_PRIORITY: Token = 0;
pub const MMCSS_HANDLE: Token = 77;
pub const PREV_MASK: Token = 0xFF;

#[derive(Default)]
pub struct FakeBackend {
    calls: RefCell<Vec<Call>>,
    fail: Option<(&'static str, u32)>,
    pub logical: usize,
}

impl FakeBackend {
    /// Fail the call named `call` (`SetThreadPriority`, ...) with error `code`.
    pub fn failing(call: &'static str, code: u32) -> Self {
        Self {
            fail: Some((call, code)),
            ..Self::default()
        }
    }

    /// A fake that reports `n` logical processors.
    pub fn with_logical(n: usize) -> Self {
        Self {
            logical: n,
            ..Self::default()
        }
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }

    fn record(&self, name: &'static str, call: Call, token: Token) -> Result<Token, SchedError> {
        self.calls.borrow_mut().push(call);
        match self.fail {
            Some((n, code)) if n == name => Err(SchedError::Os { call: name, code }),
            _ => Ok(token),
        }
    }

    fn note(&self, call: Call) {
        self.calls.borrow_mut().push(call);
    }
}

impl SchedBackend for FakeBackend {
    fn logical_processors(&self) -> usize {
        self.logical
    }
    fn set_priority_class(&self, c: PriorityClass) -> Result<Token, SchedError> {
        self.record("SetPriorityClass", Call::Class(c), PREV_CLASS)
    }
    fn restore_priority_class(&self, prev: Token) {
        self.note(Call::RestoreClass(prev));
    }
    fn set_thread_priority(&self, p: ThreadPriority) -> Result<Token, SchedError> {
        self.record("SetThreadPriority", Call::Priority(p), PREV_PRIORITY)
    }
    fn restore_thread_priority(&self, prev: Token) {
        self.note(Call::RestorePriority(prev));
    }
    fn join_mmcss(&self, task: &str) -> Result<Token, SchedError> {
        self.record(
            "AvSetMmThreadCharacteristicsW",
            Call::Mmcss(task.into()),
            MMCSS_HANDLE,
        )
    }
    fn leave_mmcss(&self, handle: Token) {
        self.note(Call::LeaveMmcss(handle));
    }
    fn pin_current_thread(&self, cpu: usize, mode: PinMode) -> Result<Token, SchedError> {
        self.record("SetThreadAffinityMask", Call::Pin(cpu, mode), PREV_MASK)
    }
    fn unpin_current_thread(&self, mode: PinMode, prev: Token) {
        self.note(Call::Unpin(mode, prev));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_fails_only_the_named_call() {
        let b = FakeBackend::failing("SetPriorityClass", 9);
        assert_eq!(
            b.set_priority_class(PriorityClass::High),
            Err(SchedError::Os {
                call: "SetPriorityClass",
                code: 9
            })
        );
        assert_eq!(
            b.set_thread_priority(ThreadPriority::Highest),
            Ok(PREV_PRIORITY)
        );
        b.restore_priority_class(5);
        assert_eq!(b.calls().len(), 3);
        assert_eq!(b.calls()[2], Call::RestoreClass(5));
        assert_eq!(b.logical_processors(), 0);
    }
}
