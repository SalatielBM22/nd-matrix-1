//! OWNER: W3-NINT. Test-only recorder of the data accesses native code makes, so the memory
//! lowerers can be compared with the interpreter on the ordered access log of the testkit
//! `LogBus` (`(kind, address, value, pc)` per access, design note 8, L0).
//!
//! Native code reads and writes the page arena directly, so no bus sees an access. While a
//! [`Recorder`] is alive on a thread, (1) the memory lowerers emit, after each fast-path access,
//! a few stores that append `(kind, guest address, stored value, pc)` to the recorder's buffer
//! (`lower_mem::access::record`; nothing is emitted otherwise, and nothing at all in a
//! non-test build), and (2) `NativeCtl::new` hands the buffer to the code through `ctl.pad`
//! (`abi::CTL_PAD`, a pointer split in two words).
//!
//! Buffer layout (`u32` words, every one an [`AtomicU32`] so that the foreign writes through
//! the raw pointer are legal for the Rust side that reads them): word 0 is the entry count,
//! words 1 to 3 are unused, entry `i` starts at word `4 + 4 * i`. At most [`CAP`] entries.
//! The entry kinds are those of `testkit::logbus::kind`; a load logs value 0 like `LogBus`.

use crate::machine::sb::testkit::logbus::kind;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Entries one recorder holds; native code never checks the bound (a trace has at most 128 uops
/// of at most 15 accesses each, and a recorder is cleared between runs).
pub(crate) const CAP: usize = 4096;
/// Offset of entry 0 in bytes (the count word and three unused words come first).
pub(crate) const ENTRIES: i32 = 16;

thread_local! {
    static RECORDING: Cell<bool> = const { Cell::new(false) };
    static ACTIVE: RefCell<Option<Arc<[AtomicU32]>>> = const { RefCell::new(None) };
}

/// Whether the lowerers of this thread emit access records.
pub(crate) fn recording() -> bool {
    RECORDING.with(Cell::get)
}

/// The buffer address of the active recorder as the two `ctl.pad` words (low, high), `[0, 0]`
/// when there is none.
pub(crate) fn active_pad() -> [u32; 2] {
    ACTIVE.with(|a| {
        a.borrow().as_ref().map_or([0, 0], |buf| {
            let p = buf.as_ptr() as usize as u64;
            [p as u32, (p >> 32) as u32]
        })
    })
}

/// A live recording session of this thread (dropped: recording stops).
pub(crate) struct Recorder {
    buf: Arc<[AtomicU32]>,
}

impl Recorder {
    /// Start recording on this thread.
    ///
    /// # Panics
    /// When a recorder is already alive on the thread.
    pub fn start() -> Self {
        let buf: Arc<[AtomicU32]> = (0..4 + 4 * CAP).map(|_| AtomicU32::new(0)).collect();
        ACTIVE.with(|a| {
            assert!(a.borrow().is_none(), "one recorder per thread");
            *a.borrow_mut() = Some(buf.clone());
        });
        RECORDING.with(|r| r.set(true));
        Self { buf }
    }

    /// Forget the entries (the next run starts a new log).
    pub fn clear(&self) {
        self.buf[0].store(0, Ordering::Relaxed);
    }

    /// The entries recorded so far, in order.
    pub fn entries(&self) -> Vec<(u8, u32, u32, u32)> {
        let n = (self.buf[0].load(Ordering::Relaxed) as usize).min(CAP);
        (0..n)
            .map(|i| {
                let w = |j: usize| self.buf[4 + 4 * i + j].load(Ordering::Relaxed);
                (w(0) as u8, w(1), w(2), w(3))
            })
            .collect()
    }

    /// The entries as a `LogBus` log (for `LogBus::diff`).
    pub fn as_bus(&self) -> crate::machine::sb::testkit::LogBus {
        let mut bus = crate::machine::sb::testkit::LogBus::default();
        bus.log = self.entries();
        bus
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        RECORDING.with(|r| r.set(false));
        ACTIVE.with(|a| *a.borrow_mut() = None);
    }
}

/// Run `f` with recording on for the lowering only (no buffer is handed to a run): used by the
/// tests that look at the emitted IR.
pub(crate) fn lowering_only<R>(f: impl FnOnce() -> R) -> R {
    struct Off(bool);
    impl Drop for Off {
        fn drop(&mut self) {
            RECORDING.with(|r| r.set(self.0));
        }
    }
    let _restore = Off(RECORDING.with(|r| r.replace(true)));
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorder_switches_the_thread_on_and_off_and_hands_out_its_buffer() {
        assert!(!recording());
        assert_eq!(active_pad(), [0, 0]);
        {
            let r = Recorder::start();
            assert!(recording());
            let pad = active_pad();
            assert_ne!(pad, [0, 0]);
            assert_eq!(
                u64::from(pad[0]) | u64::from(pad[1]) << 32,
                r.buf.as_ptr() as usize as u64
            );
            assert!(r.entries().is_empty());
            // an entry written the way native code writes it
            r.buf[0].store(1, Ordering::Relaxed);
            for (j, v) in [kind::STORE16 as u32, 0x1002, 0xBEEF, 0xC000_0004]
                .iter()
                .enumerate()
            {
                r.buf[4 + j].store(*v, Ordering::Relaxed);
            }
            assert_eq!(
                r.entries(),
                vec![(kind::STORE16, 0x1002, 0xBEEF, 0xC000_0004)]
            );
            assert_eq!(r.as_bus().log, r.entries());
            r.clear();
            assert!(r.entries().is_empty());
        }
        assert!(!recording());
        assert_eq!(active_pad(), [0, 0]);
    }

    #[test]
    fn lowering_only_restores_the_flag_and_a_second_recorder_is_refused() {
        assert!(lowering_only(recording));
        assert!(!recording());
        let _r = Recorder::start();
        let again = std::panic::catch_unwind(Recorder::start);
        assert!(again.is_err());
    }

    #[test]
    fn the_layout_constants_match_the_buffer() {
        assert_eq!(ENTRIES as usize, 4 * std::mem::size_of::<u32>());
        assert_eq!(CAP * 16 + ENTRIES as usize, 4 * (4 + 4 * CAP));
    }
}
