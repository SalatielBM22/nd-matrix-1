//! Win32 backend (cfg(windows)) plus the pure helpers it uses, which compile and are tested on
//! every platform.
//!
//! Raw FFI like `cpu_clock.rs` (no new dependency: `windows-sys` is only a transitive crate of
//! other dependencies here, and its MIT/Apache-2.0 terms are in `about.toml`'s accepted list, so
//! switching later is possible). `avrt.lib` ships with the Windows SDK.
//!
//! Provenance: ASSUMED. The constants are the documented Win32 values, typed from memory of the
//! headers; the Windows CI job compiles and links this file and runs the pure tests below, but
//! no test reads the values back from the OS. A cross-check against
//! `windows_sys::Win32::System::Threading` would justify VERIFIED (not done: the crate is not a
//! direct dependency). The Win32 calls were never exercised on Windows.
use super::{PriorityClass, SchedError, ThreadPriority};

/// ASSUMED: `NORMAL_PRIORITY_CLASS` = 0x20 (`processthreadsapi.h`), from memory.
pub const NORMAL_PRIORITY_CLASS: u32 = 0x20;
/// ASSUMED: `HIGH_PRIORITY_CLASS` = 0x80, from memory. `REALTIME_PRIORITY_CLASS` (0x100) is
/// deliberately not defined.
pub const HIGH_PRIORITY_CLASS: u32 = 0x80;
/// ASSUMED: `THREAD_PRIORITY_NORMAL` = 0, from memory.
pub const THREAD_PRIORITY_NORMAL: i32 = 0;
/// ASSUMED: `THREAD_PRIORITY_HIGHEST` = 2, from memory.
pub const THREAD_PRIORITY_HIGHEST: i32 = 2;
/// ASSUMED: `THREAD_PRIORITY_TIME_CRITICAL` = 15, from memory.
pub const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;

pub fn class_value(c: PriorityClass) -> u32 {
    match c {
        PriorityClass::Normal => NORMAL_PRIORITY_CLASS,
        PriorityClass::High => HIGH_PRIORITY_CLASS,
    }
}

pub fn priority_value(p: ThreadPriority) -> i32 {
    match p {
        ThreadPriority::Normal => THREAD_PRIORITY_NORMAL,
        ThreadPriority::Highest => THREAD_PRIORITY_HIGHEST,
        ThreadPriority::TimeCritical => THREAD_PRIORITY_TIME_CRITICAL,
    }
}

/// Single-bit affinity mask for `cpu`; error beyond the 64 bits of one processor group.
pub fn affinity_mask(cpu: usize) -> Result<usize, SchedError> {
    if cpu >= usize::BITS as usize {
        return Err(SchedError::InvalidPolicy("cpu beyond the affinity mask"));
    }
    Ok(1usize << cpu)
}

/// NUL-terminated UTF-16 for the `W` calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Counts the users of the process-wide priority class so that only the first raises it and only
/// the last puts the original back (the class is shared by every guard of the process).
#[derive(Debug, Default)]
pub struct ClassGate {
    users: usize,
    original: u32,
}

impl ClassGate {
    /// A user arrives. `current` reads the class, `set` raises it; both run for the first user
    /// only. A failure leaves the count unchanged. Returns the original class.
    pub fn enter<E>(
        &mut self,
        current: impl FnOnce() -> Result<u32, E>,
        set: impl FnOnce() -> Result<(), E>,
    ) -> Result<u32, E> {
        if self.users == 0 {
            let original = current()?;
            set()?;
            self.original = original;
        }
        self.users += 1;
        Ok(self.original)
    }

    /// A user leaves. `restore` runs with the original class for the last one.
    pub fn leave(&mut self, restore: impl FnOnce(u32)) {
        if self.users == 0 {
            return;
        }
        self.users -= 1;
        if self.users == 0 {
            restore(self.original);
        }
    }

    #[cfg(test)]
    pub fn users(&self) -> usize {
        self.users
    }
}

#[cfg(windows)]
pub use imp::WindowsBackend;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::runner::rt_sched::{PinMode, SchedBackend, Token};
    use std::sync::Mutex;

    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetCurrentThread() -> isize;
        fn GetLastError() -> u32;
        fn GetPriorityClass(process: isize) -> u32;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
        fn GetThreadPriority(thread: isize) -> i32;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        /// Returns the previous mask, 0 on failure.
        fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
        /// Returns the previous ideal processor, `u32::MAX` on failure.
        fn SetThreadIdealProcessor(thread: isize, ideal: u32) -> u32;
    }

    #[link(name = "avrt")]
    extern "system" {
        /// Returns the MMCSS task handle, 0 on failure.
        fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> isize;
        fn AvRevertMmThreadCharacteristics(handle: isize) -> i32;
    }

    /// The process-wide class has one gate for the whole process.
    static CLASS: Mutex<ClassGate> = Mutex::new(ClassGate {
        users: 0,
        original: 0,
    });

    fn last(call: &'static str) -> SchedError {
        // SAFETY: GetLastError has no preconditions.
        let code = unsafe { GetLastError() };
        SchedError::Os { call, code }
    }

    /// The Win32 backend. Stateless except for the process class gate.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct WindowsBackend;

    impl SchedBackend for WindowsBackend {
        fn logical_processors(&self) -> usize {
            std::thread::available_parallelism().map_or(1, |n| n.get())
        }

        fn set_priority_class(&self, class: PriorityClass) -> Result<Token, SchedError> {
            let mut gate = CLASS.lock().unwrap_or_else(|e| e.into_inner());
            gate.enter(
                || {
                    // SAFETY: the process pseudo-handle is always valid.
                    match unsafe { GetPriorityClass(GetCurrentProcess()) } {
                        0 => Err(last("GetPriorityClass")),
                        c => Ok(c),
                    }
                },
                || {
                    // SAFETY: the process pseudo-handle is valid; the class is a documented value.
                    match unsafe { SetPriorityClass(GetCurrentProcess(), class_value(class)) } {
                        0 => Err(last("SetPriorityClass")),
                        _ => Ok(()),
                    }
                },
            )
            .map(u64::from)
        }

        fn restore_priority_class(&self, _prev: Token) {
            let mut gate = CLASS.lock().unwrap_or_else(|e| e.into_inner());
            gate.leave(|original| {
                // SAFETY: the process pseudo-handle is always valid; `original` was read from it.
                unsafe { SetPriorityClass(GetCurrentProcess(), original) };
            });
        }

        fn set_thread_priority(&self, p: ThreadPriority) -> Result<Token, SchedError> {
            // SAFETY: the thread pseudo-handle is valid for the calling thread.
            let prev = unsafe { GetThreadPriority(GetCurrentThread()) };
            if prev == 0x7fff_ffff {
                return Err(last("GetThreadPriority"));
            }
            // SAFETY: as above.
            if unsafe { SetThreadPriority(GetCurrentThread(), priority_value(p)) } == 0 {
                return Err(last("SetThreadPriority"));
            }
            // MMCSS may have changed the level under us: read it back and say so
            // SAFETY: as above.
            if unsafe { GetThreadPriority(GetCurrentThread()) } != priority_value(p) {
                // SAFETY: as above; leave the thread as it was found
                unsafe { SetThreadPriority(GetCurrentThread(), prev) };
                return Err(SchedError::Os {
                    call: "SetThreadPriority (read back differs)",
                    code: 0,
                });
            }
            Ok(u64::from(prev as u32))
        }

        fn restore_thread_priority(&self, prev: Token) {
            // SAFETY: the thread pseudo-handle is valid for the calling thread.
            unsafe { SetThreadPriority(GetCurrentThread(), prev as u32 as i32) };
        }

        fn join_mmcss(&self, task: &str) -> Result<Token, SchedError> {
            let name = wide(task);
            let mut index = 0u32; // 0 = a new task index
                                  // SAFETY: `name` is NUL-terminated and outlives the call; `index` is a valid out ptr.
            let h = unsafe { AvSetMmThreadCharacteristicsW(name.as_ptr(), &mut index) };
            if h != 0 {
                Ok(h as u64)
            } else {
                Err(last("AvSetMmThreadCharacteristicsW"))
            }
        }

        fn leave_mmcss(&self, handle: Token) {
            // SAFETY: `handle` came from AvSetMmThreadCharacteristicsW on this thread.
            unsafe { AvRevertMmThreadCharacteristics(handle as isize) };
        }

        fn pin_current_thread(&self, cpu: usize, mode: PinMode) -> Result<Token, SchedError> {
            let mask = affinity_mask(cpu)?;
            match mode {
                PinMode::Hard => {
                    // SAFETY: valid thread pseudo-handle, single-bit mask.
                    let prev = unsafe { SetThreadAffinityMask(GetCurrentThread(), mask) };
                    if prev != 0 {
                        Ok(prev as u64)
                    } else {
                        Err(last("SetThreadAffinityMask"))
                    }
                }
                PinMode::Ideal => {
                    // SAFETY: valid thread pseudo-handle.
                    let prev = unsafe { SetThreadIdealProcessor(GetCurrentThread(), cpu as u32) };
                    if prev != u32::MAX {
                        Ok(u64::from(prev))
                    } else {
                        Err(last("SetThreadIdealProcessor"))
                    }
                }
            }
        }

        fn unpin_current_thread(&self, mode: PinMode, prev: Token) {
            match mode {
                // SAFETY: valid thread pseudo-handle; `prev` is the mask the call returned.
                PinMode::Hard => unsafe {
                    SetThreadAffinityMask(GetCurrentThread(), prev as usize);
                },
                // SAFETY: valid thread pseudo-handle.
                PinMode::Ideal => unsafe {
                    SetThreadIdealProcessor(GetCurrentThread(), prev as u32);
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_and_no_realtime_class() {
        assert_eq!(class_value(PriorityClass::High), 0x80);
        assert_ne!(class_value(PriorityClass::High), 0x100, "never REALTIME");
        assert_eq!(class_value(PriorityClass::Normal), 0x20);
        assert_eq!(priority_value(ThreadPriority::TimeCritical), 15);
        assert_eq!(priority_value(ThreadPriority::Highest), 2);
        assert_eq!(priority_value(ThreadPriority::Normal), 0);
    }

    #[test]
    fn mask_is_one_bit_and_bounded() {
        assert_eq!(affinity_mask(0), Ok(1));
        assert_eq!(affinity_mask(5), Ok(32));
        assert_eq!(affinity_mask(63), Ok(1usize << 63));
        assert!(affinity_mask(64).is_err());
    }

    #[test]
    fn wide_string_is_nul_terminated_utf16() {
        let w = wide("Pro Audio");
        assert_eq!(w.len(), 10);
        assert_eq!(w[9], 0);
        assert_eq!(w[0], u16::from(b'P'));
    }

    #[test]
    fn the_class_gate_raises_once_and_restores_when_the_last_user_leaves() {
        let mut g = ClassGate::default();
        let mut sets = 0;
        let mut restored = None;
        assert_eq!(
            g.enter(
                || Ok::<_, ()>(0x20),
                || {
                    sets += 1;
                    Ok(())
                }
            ),
            Ok(0x20)
        );
        assert_eq!(
            g.enter(
                || Ok::<_, ()>(0x80),
                || {
                    sets += 1;
                    Ok(())
                }
            ),
            Ok(0x20)
        );
        assert_eq!((sets, g.users()), (1, 2));
        g.leave(|c| restored = Some(c));
        assert_eq!(restored, None, "one user is still there");
        g.leave(|c| restored = Some(c));
        assert_eq!((restored, g.users()), (Some(0x20), 0));
        g.leave(|_| panic!("nothing left to restore"));
    }

    #[test]
    fn a_failed_raise_does_not_count_as_a_user() {
        let mut g = ClassGate::default();
        assert_eq!(g.enter(|| Ok(0x20), || Err("denied")), Err("denied"));
        assert_eq!(g.users(), 0);
        assert_eq!(
            g.enter(|| Err::<u32, _>("no class"), || Ok(())),
            Err("no class")
        );
        assert_eq!(g.users(), 0);
    }
}
