//! Layout of the structures generated code reads: `UopCtx`, [`NativeCtx`] and the `Core` fields.
//!
//! OWNER: W4-NCORE. Emitted code addresses everything by byte offset, so each offset is a
//! constant derived with `offset_of!` and pinned by a test that writes a distinctive value through
//! the real field and reads it back through the offset (a field that moved or changed type fails
//! there, not as a wrong result in a block).
//!
//! `Core` is not `repr(C)`: its offsets are valid for the build that compiled this crate, which
//! is the only build that runs the code (the JIT lives in the same process). Every field read or
//! written by generated code is a fixed-size scalar or array of scalars with a defined layout
//! (`u32`, `bool`, `u8`, `[u32; N]`, `[u64; N]`); `Vec`, `Option` and `Box<[T]>` are never read
//! through an offset (their layout is not guaranteed): `sram` travels through [`NativeCtx::sram`]
//! and the `Vec`/`Option` predicates are answered by `helpers.rs`.
use crate::core::float_ops::ExtFile;
use crate::core::types::Flags;
use crate::core::uop::run::UopRun;
use crate::core::uop::types::UopCtx;
use crate::core::Core;
use std::mem::offset_of;

/// Offset of `UopCtx::core`.
pub const CTX_CORE: usize = offset_of!(UopCtx, core);
/// Offset of `UopCtx::base_steps`.
pub const CTX_BASE_STEPS: usize = offset_of!(UopCtx, base_steps);
/// Offset of `UopCtx::done`.
pub const CTX_DONE: usize = offset_of!(UopCtx, done);
/// Offset of `UopCtx::room`.
pub const CTX_ROOM: usize = offset_of!(UopCtx, room);
/// Offset of `UopCtx::next_pc`.
pub const CTX_NEXT_PC: usize = offset_of!(UopCtx, next_pc);
/// Offset of `UopCtx::exit_idx`.
pub const CTX_EXIT_IDX: usize = offset_of!(UopCtx, exit_idx);

/// What a native block receives: the [`UopCtx`] every handler takes (first field, so a pointer to
/// this struct is a valid `*mut UopCtx`) and the per-entry values generated code needs that no
/// field of `Core` can give it.
#[repr(C)]
pub struct NativeCtx {
    pub ctx: UopCtx,
    /// Base of the SRAM image (`Core::sram`), byte offset of normal word `a` is `4 * a`.
    pub sram: *mut u8,
    /// Inline uops that took their fallback call this entry (a guard failed).
    pub fallbacks: u64,
}

/// Offset of [`NativeCtx::sram`].
pub const NCTX_SRAM: usize = offset_of!(NativeCtx, sram);
/// Offset of [`NativeCtx::fallbacks`].
pub const NCTX_FALLBACKS: usize = offset_of!(NativeCtx, fallbacks);

// Core fields. The register files and flags of PEx and PEy.
pub const CORE_R: usize = offset_of!(Core, r);
pub const CORE_S: usize = offset_of!(Core, s);
pub const CORE_I: usize = offset_of!(Core, i);
pub const CORE_M: usize = offset_of!(Core, m);
pub const CORE_L: usize = offset_of!(Core, l);
pub const CORE_MODE1: usize = offset_of!(Core, mode1);
pub const CORE_FLAGS: usize = offset_of!(Core, flags);
pub const CORE_FLAGS_Y: usize = offset_of!(Core, flags_y);
/// `ExtFile::lo` of PEx and PEy (the float extension bytes the integer writes clear).
pub const CORE_FX_LO: usize = offset_of!(Core, fx) + offset_of!(ExtFile, lo);
pub const CORE_FXY_LO: usize = offset_of!(Core, fx_y) + offset_of!(ExtFile, lo);
/// `sys.astat_extra[0]` (PEx); element 1 follows it.
pub const CORE_ASTAT: usize =
    offset_of!(Core, sys) + offset_of!(crate::core::sysregs::SysState, astat_extra);
// Memory guards.
pub const CORE_RWATCH_ON: usize = offset_of!(Core, rwatch_on);
pub const CORE_WATCH: usize = offset_of!(Core, watch);
pub const CORE_WATCH_LEN: usize = offset_of!(Core, watch_len);
pub const CORE_NW_LO: usize = offset_of!(Core, sram_code_nw_lo);
pub const CORE_NW_HI: usize = offset_of!(Core, sram_code_nw_hi);
/// `uop_run.flags` (`RF_*`).
pub const CORE_RUN_FLAGS: usize = offset_of!(Core, uop_run) + offset_of!(UopRun, flags);
/// First word of `uop_run.code_pages.bits`.
pub const CORE_CODE_BITS: usize = offset_of!(Core, uop_run)
    + offset_of!(UopRun, code_pages)
    + offset_of!(crate::core::uop::run::CodePages, bits);
/// `Option<Box<JitEngine>>`: a null pointer is `None` (guaranteed layout of `Option<Box<T>>`).
#[cfg(feature = "jit")]
pub const CORE_JIT: usize = offset_of!(Core, jit);

/// Offsets of the six condition flags inside a [`Flags`] (each a `bool`, one byte).
pub const FLAG_AZ: usize = offset_of!(Flags, az);
pub const FLAG_AN: usize = offset_of!(Flags, an);
pub const FLAG_AV: usize = offset_of!(Flags, av);
pub const FLAG_AC: usize = offset_of!(Flags, ac);
pub const FLAG_AI: usize = offset_of!(Flags, ai);
pub const FLAG_AS: usize = offset_of!(Flags, as_);
pub const FLAG_SV: usize = offset_of!(Flags, sv);
pub const FLAG_SZ: usize = offset_of!(Flags, sz);
pub const FLAG_TF: usize = offset_of!(Flags, tf);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::core_with;

    /// 64-bit targets (x86-64 and arm64, the only ones the native tier supports): an 8-byte
    /// pointer, then the counters, no padding.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn the_ctx_is_repr_c_with_the_documented_offsets() {
        assert_eq!(
            [
                CTX_CORE,
                CTX_BASE_STEPS,
                CTX_DONE,
                CTX_ROOM,
                CTX_NEXT_PC,
                CTX_EXIT_IDX
            ],
            [0, 8, 16, 20, 24, 28]
        );
        assert_eq!(std::mem::size_of::<UopCtx>(), 32);
        assert_eq!((NCTX_SRAM, NCTX_FALLBACKS), (32, 40));
    }

    /// Reads `T` at byte offset `off` of the core.
    ///
    /// # Safety
    /// `off` is the offset of a field of type `T` of `Core`.
    unsafe fn at<T: Copy>(c: &Core, off: usize) -> T {
        (c as *const Core as *const u8).add(off).cast::<T>().read()
    }

    #[test]
    fn every_core_offset_reads_the_field_it_names() {
        let mut c = core_with(&[0x0001]);
        c.r[3] = 0x1111_0003;
        c.s[4] = 0x2222_0004;
        c.i[5] = 0x3333_0005;
        c.m[6] = 0x4444_0006;
        c.l[7] = 0x5555_0007;
        c.mode1 = 0x6666_0008;
        c.flags.az = true;
        c.flags_y.av = true;
        c.fx.lo[9] = 0x99;
        c.fx_y.lo[10] = 0xAA;
        c.sys.astat_extra = [0x7777_0001, 0x8888_0002];
        c.rwatch_on = true;
        c.watch = 0xABCD_0001;
        c.watch_len = 0xABCD_0002;
        c.sram_code_nw_lo = 0xABCD_0003;
        c.sram_code_nw_hi = 0xABCD_0004;
        c.uop_run.flags = 0x55;
        c.uop_run.code_pages.bits[2] = 0x0123_4567_89AB_CDEF;
        // SAFETY: each offset is that of the field of the stated type.
        unsafe {
            assert_eq!(at::<u32>(&c, CORE_R + 12), 0x1111_0003);
            assert_eq!(at::<u32>(&c, CORE_S + 16), 0x2222_0004);
            assert_eq!(at::<u32>(&c, CORE_I + 20), 0x3333_0005);
            assert_eq!(at::<u32>(&c, CORE_M + 24), 0x4444_0006);
            assert_eq!(at::<u32>(&c, CORE_L + 28), 0x5555_0007);
            assert_eq!(at::<u32>(&c, CORE_MODE1), 0x6666_0008);
            assert_eq!(at::<u8>(&c, CORE_FLAGS + FLAG_AZ), 1);
            assert_eq!(at::<u8>(&c, CORE_FLAGS_Y + FLAG_AV), 1);
            assert_eq!(at::<u8>(&c, CORE_FLAGS + FLAG_AV), 0);
            assert_eq!(at::<u8>(&c, CORE_FX_LO + 9), 0x99);
            assert_eq!(at::<u8>(&c, CORE_FXY_LO + 10), 0xAA);
            assert_eq!(at::<u32>(&c, CORE_ASTAT), 0x7777_0001);
            assert_eq!(at::<u32>(&c, CORE_ASTAT + 4), 0x8888_0002);
            assert_eq!(at::<u8>(&c, CORE_RWATCH_ON), 1);
            assert_eq!(at::<u32>(&c, CORE_WATCH), 0xABCD_0001);
            assert_eq!(at::<u32>(&c, CORE_WATCH_LEN), 0xABCD_0002);
            assert_eq!(at::<u32>(&c, CORE_NW_LO), 0xABCD_0003);
            assert_eq!(at::<u32>(&c, CORE_NW_HI), 0xABCD_0004);
            assert_eq!(at::<u32>(&c, CORE_RUN_FLAGS), 0x55);
            assert_eq!(at::<u64>(&c, CORE_CODE_BITS + 16), 0x0123_4567_89AB_CDEF);
        }
    }

    #[test]
    fn the_flag_offsets_are_distinct_bytes_of_the_flags_struct() {
        let o = [
            FLAG_AZ, FLAG_AN, FLAG_AV, FLAG_AC, FLAG_AI, FLAG_AS, FLAG_SV, FLAG_SZ, FLAG_TF,
        ];
        let mut sorted = o.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), o.len());
        assert!(o.iter().all(|f| *f < std::mem::size_of::<Flags>()));
        // a flag set through the field reads back as 1 at its own offset and 0 at the others
        let f = Flags {
            ac: true,
            ..Flags::default()
        };
        let p = &f as *const Flags as *const u8;
        let read = |off: usize| unsafe { p.add(off).read() };
        assert_eq!((read(FLAG_AC), read(FLAG_AZ), read(FLAG_AV)), (1, 0, 0));
    }

    #[test]
    #[cfg(feature = "jit")]
    fn an_absent_jit_engine_reads_as_a_null_pointer() {
        let c = core_with(&[0x0001]);
        // SAFETY: `jit` is an `Option<Box<_>>`, pointer sized, `None` is null.
        assert_eq!(unsafe { at::<usize>(&c, CORE_JIT) }, 0);
    }

    #[test]
    fn the_sram_window_fits_the_image_so_a_window_check_is_a_bounds_check() {
        use crate::core::SRAM_BYTES;
        assert!(super::super::inline_move::WINDOW_END as usize * 4 <= SRAM_BYTES);
    }
}
