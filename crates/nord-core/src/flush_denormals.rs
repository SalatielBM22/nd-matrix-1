//! Flush-to-zero guard for real-time audio threads (D441).
//!
//! A released note decays through the subnormal range, where one float operation costs on the
//! order of a hundred cycles on x86. The worst-case engine took 16 to 18 ms per 128-frame block
//! after a release, against 0.7 to 0.8 ms with flush-to-zero (`ns4 bench --scenario release`,
//! `docs/research/release-tail-denormals.md`). The plugin already runs under this mode
//! (nih-plug's `process_wrapper`); every other real-time caller of the engine holds this guard.

use std::marker::PhantomData;

/// MXCSR flush-to-zero (bit 15). DAZ stays off, as in nih-plug, so the standalone and the plugin
/// render under the same float mode.
/// VERIFIED: Intel SDM vol. 1 section 10.2.3; checked by `a_guard_flushes_and_then_restores`.
#[cfg(all(target_arch = "x86_64", target_feature = "sse"))]
const FLUSH_BIT: u64 = 1 << 15;

/// FPCR flush-to-zero (bit 24). Unlike the x86 mode above it also reads subnormal inputs as zero;
/// nih-plug sets the same bit for the plugin.
/// VERIFIED: Arm ARM, FPCR.FZ; checked by `a_guard_flushes_and_then_restores` on aarch64.
#[cfg(target_arch = "aarch64")]
const FLUSH_BIT: u64 = 1 << 24;

#[cfg(all(target_arch = "x86_64", target_feature = "sse"))]
fn read_control() -> u64 {
    let mut mxcsr: u32 = 0;
    // SAFETY: stores the 4-byte MXCSR into a live local.
    unsafe {
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut mxcsr, options(nostack, preserves_flags));
    }
    u64::from(mxcsr)
}

#[cfg(all(target_arch = "x86_64", target_feature = "sse"))]
fn write_control(value: u64) {
    let mxcsr = value as u32;
    // SAFETY: loads MXCSR from a live local; only the flush bit differs from what was read.
    unsafe {
        std::arch::asm!(
            "ldmxcsr [{}]",
            in(reg) &mxcsr,
            options(nostack, readonly, preserves_flags)
        );
    }
}

#[cfg(target_arch = "aarch64")]
fn read_control() -> u64 {
    let fpcr: u64;
    // SAFETY: reads a register.
    unsafe {
        std::arch::asm!("mrs {}, fpcr", out(reg) fpcr, options(nomem, nostack, preserves_flags));
    }
    fpcr
}

#[cfg(target_arch = "aarch64")]
fn write_control(value: u64) {
    // SAFETY: only the flush bit differs from what was read.
    unsafe {
        std::arch::asm!("msr fpcr, {}", in(reg) value, options(nomem, nostack, preserves_flags));
    }
}

/// Flush-to-zero is on while this value lives; dropping it restores the thread's previous mode.
/// No allocation, lock or system call. A no-op on targets other than x86_64 and aarch64.
#[must_use = "the mode is restored as soon as the guard is dropped"]
pub struct FlushDenormals {
    /// Set when this guard turned the bit on, so nested guards restore correctly.
    restore: bool,
    /// The mode is per thread: the guard must not move to another one.
    _not_send: PhantomData<*const ()>,
}

impl FlushDenormals {
    /// Whether flush-to-zero is on for the current thread (`false` where there is no such mode).
    pub fn is_active() -> bool {
        #[cfg(any(
            all(target_arch = "x86_64", target_feature = "sse"),
            target_arch = "aarch64"
        ))]
        {
            read_control() & FLUSH_BIT != 0
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse"),
            target_arch = "aarch64"
        )))]
        {
            false
        }
    }

    /// Turns flush-to-zero on for the current thread.
    pub fn enable() -> Self {
        #[cfg(any(
            all(target_arch = "x86_64", target_feature = "sse"),
            target_arch = "aarch64"
        ))]
        let restore = {
            let before = read_control();
            if before & FLUSH_BIT == 0 {
                write_control(before | FLUSH_BIT);
            }
            before & FLUSH_BIT == 0
        };
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse"),
            target_arch = "aarch64"
        )))]
        let restore = false;
        Self {
            restore,
            _not_send: PhantomData,
        }
    }
}

impl Drop for FlushDenormals {
    fn drop(&mut self) {
        #[cfg(any(
            all(target_arch = "x86_64", target_feature = "sse"),
            target_arch = "aarch64"
        ))]
        if self.restore {
            write_control(read_control() & !FLUSH_BIT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;

    fn subnormal_product() -> f32 {
        black_box(f32::MIN_POSITIVE) * black_box(0.5)
    }

    #[test]
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    fn a_guard_flushes_and_then_restores() {
        assert!(subnormal_product() > 0.0, "tests start without flushing");
        {
            let _outer = FlushDenormals::enable();
            assert!(FlushDenormals::is_active());
            assert_eq!(subnormal_product(), 0.0);
            drop(FlushDenormals::enable());
            assert_eq!(subnormal_product(), 0.0, "a nested guard must not restore");
        }
        assert!(subnormal_product() > 0.0);
    }
}
