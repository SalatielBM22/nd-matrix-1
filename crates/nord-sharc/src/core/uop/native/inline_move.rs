//! Inline emission of moves and memory (`FAM_MOVE`).
//!
//! OWNER: W5-NMOVE. Four groups, each equal to its Tier 1 handler (`exec/h_move/`):
//!
//! * `LOAD_IMM` into a data register of PEx or PEy (and the PEy twin in SIMD mode);
//! * the index modifies `MODIFY`, `MODIFY_IMM` and `BITREV_IMM`;
//! * the transfers `R/S = DM/PM(...)` and `DM/PM(...) = R/S` of the five address modes in the
//!   SRAM window (`xfer.rs`), PEx and, with `UF_SIMD`, the PEy word at `addr + 1`.
//!
//! A transfer is inline only on the plain path, and every precondition is evaluated before the
//! body writes anything; when one fails the uop branches to the call of its Tier 1 handler,
//! which then sees the unchanged core and does the whole instruction (the slow `dm_read`/`dm_write`
//! path, the circular wrap, the bit-reversed address, the watch logs, the code-cache report):
//!
//! | Guard | Handler path it keeps |
//! |---|---|
//! | `I0` / `I8` with `MODE1.BR0` / `BR8` clear (not a bit-reversed address) | `dag_out` reversal |
//! | post-modify with `MODE1.CBUFEN` clear or `L[i] == 0` (linear update) | circular wrap, `note_cb_wrap` |
//! | every address in the SRAM window `0x9_0000..0x10_0000` | `dm_read`/`dm_write` (IOP, SDRAM, devices, the short-word alias) |
//! | a load: `rwatch_on` clear | the read watch log |
//! | a store: not in `watch..watch+watch_len`, no JIT engine, outside `sram_code_nw_lo..=hi`, its code page not marked, `RF_SMC` clear | the watch log, `note_code_write`, `Exit::Smc` |
//!
//! `UF_FIN` uops need nothing more: the handler's preflight is "every access plain", which the
//! guards above imply. Loads into `I1`/`I9` with a post- or pre-modify (the broadcast load) and the
//! `OTHER` register class (system and index registers, whose write has side effects) are not
//! taken. The body reads host memory little-endian, like `u32::from_le_bytes` of `Mem::rd`
//! (the native tier supports x86-64 and arm64 only).
use super::ctx::{
    CORE_CODE_BITS, CORE_FXY_LO, CORE_FX_LO, CORE_I, CORE_L, CORE_M, CORE_MODE1, CORE_NW_HI,
    CORE_NW_LO, CORE_R, CORE_RUN_FLAGS, CORE_RWATCH_ON, CORE_S, CORE_WATCH, CORE_WATCH_LEN,
    NCTX_SRAM,
};
use super::emit::{Emitter, Env, Inline};
use super::mutant::{on, NMutant};
use super::FAM_MOVE;
use crate::core::uop::exec::h_move::layout::{
    a_ii, a_mi, a_ureg, load_imm_kind, BITREV_IMM, CLASS_OTHER, CLASS_R, CLASS_S, DIRECT, LOAD_IMM,
    MODES, MODIFY, MODIFY_IMM, POST_IMM, POST_M, PRE_IMM, PRE_M,
};
use crate::core::uop::run::{CODE_BASE, CODE_PAGE_WORDS, RF_SMC};
use crate::core::uop::types::{Uop, PAGE_SHIFT, UF_SIMD};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{types, InstBuilder, MemFlags, Value};

/// The family bit that enables this emitter in `UopConfig::families`.
pub const FAMILY: u32 = FAM_MOVE;

/// First and one past the last normal-word address of the SRAM window. VERIFIED: equal to
/// `memory::SRAM_WORDS` and to `exec::mem::in_sram_window`, checked by `the_window_is_the_interpreters`.
pub const WINDOW_START: u32 = 0x9_0000;
pub const WINDOW_END: u32 = 0x10_0000;

/// MODE1 bits of the DAG: `BR8` (bit 0), `BR0` (bit 1) and `CBUFEN` (bit 24). VERIFIED: `BR0` and
/// `BR8` by the effect on `Core::dag_out` (the constants of `dag.rs` are private), `CBUFEN` against
/// `dag::MODE1_CBUFEN`: `diff_guards::the_af_and_bit_reverse_constants_are_the_handlers_and_the_dags`
/// and `the_mode1_bits_are_the_dags`, max err 0.
pub(super) const BR8: u32 = 1;
pub(super) const BR0: u32 = 1 << 1;
const CBUFEN: u32 = 1 << 24;

/// Emitter of the inline move family.
pub(crate) struct MoveInline;

impl Emitter for MoveInline {
    fn try_emit(&mut self, env: &mut Env<'_, '_>, u: &Uop) -> Inline {
        let k =
            u.h.wrapping_sub(crate::core::uop::types::UopKind::MOVE_BASE);
        match u.h {
            h if h == load_imm_kind(CLASS_R).0 => load_imm(env, u, false),
            h if h == load_imm_kind(CLASS_S).0 => load_imm(env, u, true),
            h if h == MODIFY.0 => modify(env, u, false),
            h if h == MODIFY_IMM.0 => modify(env, u, true),
            h if h == BITREV_IMM.0 => bitrev(env, u),
            _ if k < 30 => {
                let (class, t) = ((k % 3) as u8, k / 3);
                let (mode, write) = ((t % u16::from(MODES)) as u8, t / u16::from(MODES) == 1);
                if class == CLASS_OTHER {
                    return Inline::No;
                }
                xfer(env, u, write, mode, class)
            }
            _ => Inline::No,
        }
    }
}

/// `Un = <imm>` for a data register of PEx (`s_class` false) or PEy, plus its twin in SIMD mode.
fn load_imm(env: &mut Env<'_, '_>, u: &Uop, s_class: bool) -> Inline {
    let n = usize::from(a_ureg(u.a) & 15);
    let v = env.c32(u.b);
    let simd = u.flags & UF_SIMD != 0;
    let core = env.core;
    for (is_s, wanted) in [(s_class, true), (!s_class, simd)] {
        if !wanted {
            continue;
        }
        let (regs, lo) = if is_s {
            (CORE_S, CORE_FXY_LO)
        } else {
            (CORE_R, CORE_FX_LO)
        };
        env.set_reg(regs, n, v);
        env.st8(core, lo + n, 0);
    }
    Inline::Ok
}

/// `Id = MODIFY(Is, Mm)` and `MODIFY(Is, <imm>)` with a linear buffer (`L[Is] == 0`; a circular
/// one notes the wrap and stays with the handler).
fn modify(env: &mut Env<'_, '_>, u: &Uop, imm: bool) -> Inline {
    let a = u.a;
    let (src, dst) = (a_ii(a), a_mi(a));
    let l = env.reg(CORE_L, src);
    if !on(NMutant::ModifyIgnoresCircular) {
        let linear = env.cmp_imm(IntCC::Equal, l, 0);
        env.guard(linear);
    }
    let i = env.reg(CORE_I, src);
    let delta = if imm {
        env.c32(u.b)
    } else {
        env.reg(CORE_M, (a >> 8 & 15) as usize)
    };
    let next = env.fb.ins().iadd(i, delta);
    env.set_reg(CORE_I, dst, next);
    Inline::Ok
}

/// `Id = BITREV(Is, <imm>)`: add, then reverse all 32 bits.
fn bitrev(env: &mut Env<'_, '_>, u: &Uop) -> Inline {
    let (src, dst) = (a_ii(u.a), a_mi(u.a));
    let i = env.reg(CORE_I, src);
    let sum = env.fb.ins().iadd_imm(i, i64::from(u.b as i32));
    let r = env.fb.ins().bitrev(sum);
    env.set_reg(CORE_I, dst, r);
    Inline::Ok
}

/// The byte address in the SRAM image of normal word `addr`: `sram + 4 * addr`.
fn sram_ptr(env: &mut Env<'_, '_>, addr: Value) -> Value {
    let base = match env.sram {
        Some(b) => b,
        None => {
            let nctx = env.nctx;
            env.ld64(nctx, NCTX_SRAM)
        }
    };
    let w = env.fb.ins().uextend(types::I64, addr);
    let off = env.fb.ins().ishl_imm(w, 2);
    env.fb.ins().iadd(base, off)
}

/// `i8` truth value: `addr` is in the SRAM window.
fn in_window(env: &mut Env<'_, '_>, addr: Value) -> Value {
    let d = env.fb.ins().iadd_imm(addr, -i64::from(WINDOW_START));
    env.cmp_imm(IntCC::UnsignedLessThan, d, WINDOW_END - WINDOW_START)
}

/// `i8` truth value: a store at `addr` is plain (not watched, cannot reach cached code).
/// `wr_plain` and `code_cached` of `exec/mem/mod.rs`, as one condition.
pub(super) fn store_plain(env: &mut Env<'_, '_>, addr: Value) -> Value {
    let core = env.core;
    let mut ok = env.fb.ins().iconst(types::I8, 1);
    if !on(NMutant::StoreSkipsWatch) {
        // `addr.wrapping_sub(watch) >= watch_len`
        let w = env.ld32(core, CORE_WATCH);
        let len = env.ld32(core, CORE_WATCH_LEN);
        let d = env.fb.ins().isub(addr, w);
        let not_watched = env.cmp(IntCC::UnsignedGreaterThanOrEqual, d, len);
        ok = env.fb.ins().band(ok, not_watched);
    }
    let guards = !on(NMutant::StoreSkipsCodeGuard);
    if guards {
        // no JIT engine
        #[cfg(feature = "jit")]
        {
            let j = env.ld64(core, super::ctx::CORE_JIT);
            let none = env.fb.ins().icmp_imm(IntCC::Equal, j, 0);
            ok = env.fb.ins().band(ok, none);
        }
        // outside the extent of the decode cache: `addr < nw_lo || addr > nw_hi`
        if !on(NMutant::StoreSkipsNwRange) {
            let (lo, hi) = (env.ld32(core, CORE_NW_LO), env.ld32(core, CORE_NW_HI));
            // both ends are inside the extent (`wr_fast`: `addr >= lo && addr <= hi`)
            let (lt, le) = (IntCC::UnsignedLessThan, IntCC::UnsignedLessThanOrEqual);
            let (gt, ge) = (
                IntCC::UnsignedGreaterThan,
                IntCC::UnsignedGreaterThanOrEqual,
            );
            let below_cc = [lt, le][usize::from(on(NMutant::StoreNwRangeLoOpen))];
            let above_cc = [gt, ge][usize::from(on(NMutant::StoreNwRangeHiOpen))];
            let below = env.cmp(below_cc, addr, lo);
            let above = env.cmp(above_cc, addr, hi);
            let outside = env.fb.ins().bor(below, above);
            ok = env.fb.ins().band(ok, outside);
        }
        if !on(NMutant::StoreSkipsPageBit) {
            // its code page is not marked: bits[(page >> 6) & 63] >> (page & 63) & 1, page of the
            // short word `2 * addr`
            let fs = env.fb.ins().ishl_imm(addr, 1);
            let rel = env.fb.ins().iadd_imm(fs, -i64::from(CODE_BASE));
            let page = env.fb.ins().ushr_imm(rel, i64::from(PAGE_SHIFT));
            let wi = env.fb.ins().ushr_imm(page, 6);
            let wi = env.fb.ins().band_imm(wi, (CODE_PAGE_WORDS - 1) as i64);
            let wi = env.fb.ins().uextend(types::I64, wi);
            let off = env.fb.ins().ishl_imm(wi, 3);
            let at = env.fb.ins().iadd(core, off);
            let word =
                env.fb
                    .ins()
                    .load(types::I64, MemFlags::trusted(), at, CORE_CODE_BITS as i32);
            let bit = env.fb.ins().band_imm(page, 63);
            let bit = env.fb.ins().uextend(types::I64, bit);
            let sh = env.fb.ins().ushr(word, bit);
            let marked = env.fb.ins().band_imm(sh, 1);
            let unmarked = env.fb.ins().icmp_imm(IntCC::Equal, marked, 0);
            ok = env.fb.ins().band(ok, unmarked);
        }
        // a store cannot report self-modified code the flag already holds (`Mem::finish`)
        if !on(NMutant::StoreSkipsSmcFlag) {
            let flags = env.ld32(core, CORE_RUN_FLAGS);
            let clean = env.fb.ins().band_imm(flags, i64::from(RF_SMC));
            let clean = env.fb.ins().icmp_imm(IntCC::Equal, clean, 0);
            ok = env.fb.ins().band(ok, clean);
        }
    }
    ok
}

/// One transfer (`xfer.rs::xfer`) of write/read `write`, address `mode` and register `class`.
fn xfer(env: &mut Env<'_, '_>, u: &Uop, write: bool, mode: u8, class: u8) -> Inline {
    let (a, b) = (u.a, u.b);
    let (ii, mi, n) = (a_ii(a), a_mi(a), usize::from(a_ureg(a) & 15));
    let second = u.flags & UF_SIMD != 0;
    // the broadcast load of I1 / I9 is the handler's
    if !write && mode != DIRECT && (ii == 1 || ii == 9) {
        return Inline::No;
    }
    let core = env.core;
    let i_reg = env.reg(CORE_I, ii);
    let addr = match mode {
        POST_M | POST_IMM => i_reg,
        PRE_M => {
            let m = env.reg(CORE_M, mi);
            env.fb.ins().iadd(i_reg, m)
        }
        PRE_IMM => env.fb.ins().iadd_imm(i_reg, i64::from(b as i32)),
        _ => env.c32(b),
    };
    let mut ok = in_window(env, addr);
    let addr1 = env.fb.ins().iadd_imm(addr, 1);
    if second && !on(NMutant::SimdTwinWindowLoose) {
        let w1 = in_window(env, addr1);
        ok = env.fb.ins().band(ok, w1);
    }
    if mode != DIRECT && (ii == 0 || ii == 8) {
        // an address that is not bit-reversed
        let m = env.ld32(core, CORE_MODE1);
        let br = env
            .fb
            .ins()
            .band_imm(m, i64::from(if ii == 0 { BR0 } else { BR8 }));
        let plain = env.fb.ins().icmp_imm(IntCC::Equal, br, 0);
        ok = env.fb.ins().band(ok, plain);
    }
    let next = if mode <= POST_IMM {
        if !on(NMutant::PostModifyIgnoresCircular) {
            // linear update: no circular buffering, or an empty buffer (`L == 0`)
            let m1 = env.ld32(core, CORE_MODE1);
            let cb = env.fb.ins().band_imm(m1, i64::from(CBUFEN));
            let off = env.fb.ins().icmp_imm(IntCC::Equal, cb, 0);
            let l = env.reg(CORE_L, ii);
            let empty = env.cmp_imm(IntCC::Equal, l, 0);
            let linear = env.fb.ins().bor(off, empty);
            ok = env.fb.ins().band(ok, linear);
        }
        let delta = if mode == POST_M {
            env.reg(CORE_M, mi)
        } else {
            env.c32(b)
        };
        Some(env.fb.ins().iadd(i_reg, delta))
    } else {
        None
    };
    if write {
        let p = store_plain(env, addr);
        ok = env.fb.ins().band(ok, p);
        if second && !on(NMutant::SimdStoreTwinUnchecked) {
            let p1 = store_plain(env, addr1);
            ok = env.fb.ins().band(ok, p1);
        }
    } else {
        if !on(NMutant::LoadSkipsRwatch) {
            let rw = env.ld_bool(core, CORE_RWATCH_ON);
            let no_rwatch = env.cmp_imm(IntCC::Equal, rw, 0);
            ok = env.fb.ins().band(ok, no_rwatch);
        }
    }
    env.guard(ok);
    // every guard held: the body
    let p0 = sram_ptr(env, addr);
    let twin_addr = if on(NMutant::LoadWrongTwin) && !write {
        addr
    } else if on(NMutant::SimdTwinWindowLoose) {
        // the mutant skips the window test of `addr + 1`; clamp the pointer into the image so
        // that the mutant reads and writes inside it (the wrong word, which the comparison sees)
        env.fb.ins().band_imm(addr1, i64::from(WINDOW_END - 1))
    } else {
        addr1
    };
    let p1 = sram_ptr(env, twin_addr);
    let (own, other) = if class == CLASS_R {
        ((CORE_R, CORE_FX_LO), (CORE_S, CORE_FXY_LO))
    } else {
        ((CORE_S, CORE_FXY_LO), (CORE_R, CORE_FX_LO))
    };
    if write {
        let (c0, c1) = (env.reg(own.0, n), env.reg(other.0, n));
        env.fb.ins().store(MemFlags::trusted(), c0, p0, 0);
        if second {
            env.fb.ins().store(MemFlags::trusted(), c1, p1, 0);
        }
    } else {
        let v0 = env.fb.ins().load(types::I32, MemFlags::trusted(), p0, 0);
        env.set_reg(own.0, n, v0);
        env.st8(core, own.1 + n, 0);
        if second {
            let v1 = env.fb.ins().load(types::I32, MemFlags::trusted(), p1, 0);
            env.set_reg(other.0, n, v1);
            env.st8(core, other.1 + n, 0);
        }
    }
    if let Some(next) = next {
        env.set_reg(CORE_I, ii, next);
    }
    Inline::Ok
}

#[cfg(test)]
mod tests {
    use super::super::emit::tests::with_env;
    use super::*;
    use crate::core::uop::exec::h_move::layout::xfer_kind;
    use crate::core::uop::types::UopKind;

    #[test]
    fn the_window_is_the_interpreters() {
        assert_eq!(
            (WINDOW_START, WINDOW_END),
            (
                crate::core::memory::SRAM_WORDS.start,
                crate::core::memory::SRAM_WORDS.end
            )
        );
        assert!(crate::core::uop::exec::mem::in_sram_window(WINDOW_START));
        assert!(!crate::core::uop::exec::mem::in_sram_window(
            WINDOW_START - 1
        ));
        assert!(crate::core::uop::exec::mem::in_sram_window(WINDOW_END - 1));
        assert!(!crate::core::uop::exec::mem::in_sram_window(WINDOW_END));
    }

    #[test]
    fn the_mode1_bits_are_the_dags() {
        assert_eq!((BR8, BR0, CBUFEN), (1, 2, crate::core::dag::MODE1_CBUFEN));
    }

    #[test]
    fn the_kind_decode_matches_xfer_kind_for_every_kind() {
        for write in [false, true] {
            for mode in 0..MODES {
                for class in [CLASS_R, CLASS_S, CLASS_OTHER] {
                    let k = xfer_kind(write, mode, class).0 - UopKind::MOVE_BASE;
                    let (c, t) = ((k % 3) as u8, k / 3);
                    assert_eq!(
                        (c, (t % u16::from(MODES)) as u8, t / u16::from(MODES) == 1),
                        (class, mode, write)
                    );
                }
            }
        }
    }

    #[test]
    fn broadcast_loads_other_registers_and_foreign_kinds_are_declined() {
        let cases = [
            // R = DM(I1, M0) post-modify: the broadcast load
            (xfer_kind(false, POST_M, CLASS_R), 1u32),
            (xfer_kind(false, PRE_IMM, CLASS_R), 9),
            // a system or index register: the OTHER class
            (xfer_kind(false, POST_M, CLASS_OTHER), 2),
            (xfer_kind(true, PRE_M, CLASS_OTHER), 2),
            (UopKind(LOAD_IMM + 2), 0),
            (UopKind::NOP, 0),
            (UopKind(UopKind::MOVE_BASE + 0x2A), 0),
        ];
        for (kind, ii) in cases {
            let declined = with_env(|env| {
                let u = Uop::new(kind, 1, 0, ii, 0);
                matches!(MoveInline.try_emit(env, &u), Inline::No)
            });
            assert!(declined, "{kind:?} ii {ii}");
        }
    }
}
