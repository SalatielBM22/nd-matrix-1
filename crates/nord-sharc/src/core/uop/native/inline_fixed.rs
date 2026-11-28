//! Inline emission of the fixed-point ALU (`FAM_FIXED`).
//!
//! OWNER: W5-NMOVE. The body of `exec/h_fixed/run.rs::exec` for the ALU kinds listed in
//! [`INLINE_OPS`], with the condition codes of `cond.rs`, on PEx and (with `UF_SIMD`) PEy:
//!
//! 1. both conditions are evaluated from the entry state (`cond`, then `cond_for(true)`);
//! 2. the effect of each element is computed from the entry state: result, the six flags and, for
//!    a compare, the bit shifted into CACC; nothing is written yet;
//! 3. an element whose condition holds and whose add or subtract overflows (AV) is the bail of
//!    the handler (`Eff::sticky != 0`: the interpreter must raise the exception). The inline
//!    body does not reproduce the raise: it branches to the fallback, which calls the handler
//!    with the core untouched and gets the same `Slow`;
//! 4. then PEx and PEy commit: register, `fx.lo[n] = 0`, flags (AI cleared), ASTAT extra with AF
//!    cleared and CACC shifted in for a compare.
//!
//! Ops not listed (`avg`, `abs`, `clip`, the multiplier, the shifter, the multifunctions) are
//! calls of their handlers. Every formula below is the one of `h_fixed/alu.rs`; the differential
//! tests (`diff_fixed.rs`) run each listed op against the interpreter on edge operands, both
//! element modes and conditional forms, and a mutant per planted fault shows they would fail.
use super::cond;
use super::ctx::{
    CORE_ASTAT, CORE_FLAGS, CORE_FLAGS_Y, CORE_FXY_LO, CORE_FX_LO, CORE_R, CORE_S, FLAG_AC,
    FLAG_AI, FLAG_AN, FLAG_AS, FLAG_AV, FLAG_AZ,
};
use super::emit::{Emitter, Env, Inline};
use super::mutant::{on, NMutant};
use super::FAM_FIXED;
use crate::core::uop::exec::h_fixed::kinds::{alu_op_of, nxy};
use crate::core::uop::types::{Uop, UF_SIMD};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{types, InstBuilder, Value};

/// The family bit that enables this emitter in `UopConfig::families`.
pub const FAMILY: u32 = FAM_FIXED;

/// The fixed ALU opcodes emitted inline: `ADD`, `SUB`, `ADD +C`, `SUB +C`, `COMP`, `COMPU`,
/// `PASS`, `-Rx`, `Rx + CI`, `Rx + CI - 1`, `Rx + 1`, `Rx - 1`, `AND`, `OR`, `XOR`, `NOT`, `MIN`,
/// `MAX`. VERIFIED: the opcode numbers are those of `h_fixed::kinds::ALU_OPS` (a subset, checked
/// by `the_inline_ops_are_alu_ops`).
pub const INLINE_OPS: [u8; 18] = [
    0x01, 0x02, 0x05, 0x06, 0x0A, 0x0B, 0x21, 0x22, 0x25, 0x26, 0x29, 0x2A, 0x40, 0x41, 0x42, 0x43,
    0x61, 0x62,
];

/// ASTAT extra bit 10 (AF). VERIFIED: the Tier 1 fixed ALU handler clears exactly this bit of
/// `ASTAT_extra` and no other, measured by running the handler on an all-ones ASTAT in
/// `diff_guards::the_af_and_bit_reverse_constants_are_the_handlers_and_the_dags`, max err 0 (the
/// constant of `h_fixed/eff.rs` is private to that module, so the test reads its effect).
pub(super) const AF: u32 = 1 << 10;

/// Emitter of the inline fixed-point family.
pub(crate) struct FixedInline;

/// The effect of one element, as values.
struct Effect {
    /// New value of `Rn`, none for a compare.
    result: Option<Value>,
    /// AZ, AN, AV, AC, AS as `i32` 0 or 1 (AI is always cleared).
    flags: [Value; 5],
    /// Bit shifted into CACC by a compare (`i32` 0 or 1).
    cacc: Option<Value>,
    /// `i8` truth value: this element would raise an arithmetic exception.
    bail: Option<Value>,
}

impl Emitter for FixedInline {
    fn try_emit(&mut self, env: &mut Env<'_, '_>, u: &Uop) -> Inline {
        let Some(op) = alu_op_of(u.h).filter(|op| INLINE_OPS.contains(op)) else {
            return Inline::No;
        };
        let code = u.b & 31;
        if !cond::supported(code) {
            return Inline::No;
        }
        let simd = u.flags & UF_SIMD != 0;
        let (n, x, y) = nxy(u.a);
        let elems: &[bool] = if simd { &[false, true] } else { &[false] };
        // 1 and 2: conditions and effects from the entry state
        let mut oks = Vec::new();
        let mut fx = Vec::new();
        for &e in elems {
            oks.push((code != 31).then(|| cond::value(env, e, code)));
            fx.push(effect(env, op, e, usize::from(x), usize::from(y)));
        }
        // 3: the bail of an element that runs
        if !on(NMutant::AluSkipsBail) {
            let mut bail: Option<Value> = None;
            for (ok, f) in oks.iter().zip(&fx) {
                let Some(b) = f.bail else { continue };
                let b = match ok {
                    Some(ok) => env.fb.ins().band(b, *ok),
                    None => b,
                };
                bail = Some(bail.map_or(b, |a| env.fb.ins().bor(a, b)));
            }
            if let Some(b) = bail {
                let no = env.fb.ins().bxor_imm(b, 1);
                env.guard(no);
            }
        }
        // 4: commit PEx, then PEy
        for ((&e, ok), f) in elems.iter().zip(&oks).zip(&fx) {
            match ok {
                None => commit(env, e, usize::from(n), f),
                Some(ok) => {
                    let (run, cont) = (env.fb.create_block(), env.fb.create_block());
                    env.fb.ins().brif(*ok, run, &[], cont, &[]);
                    env.fb.switch_to_block(run);
                    env.fb.seal_block(run);
                    commit(env, e, usize::from(n), f);
                    env.fb.ins().jump(cont, &[]);
                    env.fb.switch_to_block(cont);
                    env.fb.seal_block(cont);
                }
            }
        }
        Inline::Ok
    }
}

/// Register array base of the element.
fn regs(y: bool) -> usize {
    if y {
        CORE_S
    } else {
        CORE_R
    }
}

/// `x + y + cin` and its flags: `(result, AC, AV)` as `i32` values, `cin` an `i32` 0 or 1.
/// With `sub`, `y` enters complemented and the exact value is `x - y + cin - 1`
/// (`Core::fixed_add`, `fixed_sub`).
fn add_sub(
    env: &mut Env<'_, '_>,
    x: Value,
    y: Value,
    cin: Value,
    sub: bool,
) -> (Value, Value, Value) {
    let fb = &mut *env.fb;
    let yy = if sub { fb.ins().bnot(y) } else { y };
    let (zx, zy, zc) = (
        fb.ins().uextend(types::I64, x),
        fb.ins().uextend(types::I64, yy),
        fb.ins().uextend(types::I64, cin),
    );
    let t = fb.ins().iadd(zx, zy);
    let t = fb.ins().iadd(t, zc);
    let r = fb.ins().ireduce(types::I32, t);
    let carry_bit = if on(NMutant::AluCarry) { 31 } else { 32 };
    let c = fb.ins().ushr_imm(t, carry_bit);
    let c = fb.ins().band_imm(c, 1);
    let ac = fb.ins().ireduce(types::I32, c);
    let (sx, sy, sc) = (
        fb.ins().sextend(types::I64, x),
        fb.ins().sextend(types::I64, y),
        fb.ins().uextend(types::I64, cin),
    );
    let exact = if sub {
        let d = fb.ins().isub(sx, sy);
        let d = fb.ins().iadd(d, sc);
        fb.ins().iadd_imm(d, -1)
    } else {
        let s = fb.ins().iadd(sx, sy);
        fb.ins().iadd(s, sc)
    };
    let sr = fb.ins().sextend(types::I64, r);
    let av = fb.ins().icmp(IntCC::NotEqual, sr, exact);
    let av = fb.ins().uextend(types::I32, av);
    (r, ac, av)
}

/// The effect of opcode `op` on one element, computed from the entry state.
fn effect(env: &mut Env<'_, '_>, op: u8, y: bool, rx: usize, ry: usize) -> Effect {
    let base = regs(y);
    let zero = env.c32(0);
    let one = env.c32(1);
    let ci = {
        let off = if y { CORE_FLAGS_Y } else { CORE_FLAGS } + FLAG_AC;
        let core = env.core;
        env.ld_bool(core, off)
    };
    let x = env.reg(base, rx);
    let yv = env.reg(base, ry);
    // an add or subtract: (x, y, cin, sub)
    let arith = match op {
        0x01 => Some((x, yv, zero, false)),
        0x02 => Some((x, yv, one, true)),
        0x05 => Some((x, yv, ci, false)),
        0x06 => Some((x, yv, ci, true)),
        0x22 => Some((zero, x, one, true)),
        0x25 => Some((x, zero, ci, false)),
        0x26 => Some((x, zero, ci, true)),
        0x29 => Some((x, one, zero, false)),
        0x2A => Some((x, one, one, true)),
        _ => None,
    };
    if let Some((a, b, c, sub)) = arith {
        let (r, ac, av) = add_sub(env, a, b, c, sub);
        let bail = env.i2b(av);
        return Effect {
            result: Some(r),
            flags: [flag_z(env, r), flag_n(env, r), av, ac, zero],
            cacc: None,
            bail: Some(bail),
        };
    }
    if op == 0x0A || op == 0x0B {
        let (lt, gt) = if op == 0x0A {
            (IntCC::SignedLessThan, IntCC::SignedGreaterThan)
        } else {
            (IntCC::UnsignedLessThan, IntCC::UnsignedGreaterThan)
        };
        let eq = env.cmp(IntCC::Equal, x, yv);
        let less = env.cmp(lt, x, yv);
        let greater = env.cmp(gt, x, yv);
        let (eq, less, greater) = (env.b2i(eq), env.b2i(less), env.b2i(greater));
        return Effect {
            result: None,
            flags: [eq, less, zero, zero, zero],
            cacc: Some(greater),
            bail: None,
        };
    }
    let r = match op {
        0x21 => x,
        0x40 => env.fb.ins().band(x, yv),
        0x41 => env.fb.ins().bor(x, yv),
        0x42 => env.fb.ins().bxor(x, yv),
        0x43 => env.fb.ins().bnot(x),
        0x61 => env.fb.ins().smin(x, yv),
        _ => env.fb.ins().smax(x, yv),
    };
    Effect {
        result: Some(r),
        flags: [flag_z(env, r), flag_n(env, r), zero, zero, zero],
        cacc: None,
        bail: None,
    }
}

/// AZ of a result as `i32` 0 or 1.
fn flag_z(env: &mut Env<'_, '_>, r: Value) -> Value {
    let z = env.cmp_imm(IntCC::Equal, r, 0);
    env.b2i(z)
}

/// AN of a result: its sign bit.
fn flag_n(env: &mut Env<'_, '_>, r: Value) -> Value {
    env.fb.ins().ushr_imm(r, 31)
}

/// Applies the effect to one element: register, `fx.lo`, flags with AI cleared, ASTAT.
fn commit(env: &mut Env<'_, '_>, y: bool, n: usize, f: &Effect) {
    let core = env.core;
    if let Some(r) = f.result {
        env.set_reg(regs(y), n & 15, r);
        if !on(NMutant::AluNoFxClear) {
            env.st8(core, if y { CORE_FXY_LO } else { CORE_FX_LO } + (n & 15), 0);
        }
    }
    let fl = if y { CORE_FLAGS_Y } else { CORE_FLAGS };
    for (off, v) in [FLAG_AZ, FLAG_AN, FLAG_AV, FLAG_AC, FLAG_AS]
        .into_iter()
        .zip(f.flags)
    {
        env.st_bool(core, fl + off, v);
    }
    env.st8(core, fl + FLAG_AI, 0);
    // ASTAT extra: AF cleared, then CACC shifted in (`eff::commit` applies them in this order)
    let at = CORE_ASTAT + 4 * usize::from(y);
    let a = env.ld32(core, at);
    let a = if on(NMutant::AluKeepsAf) {
        a
    } else {
        env.fb.ins().band_imm(a, i64::from(!AF))
    };
    let a = match f.cacc {
        None => a,
        Some(g) => {
            let fb = &mut *env.fb;
            let keep = fb.ins().band_imm(a, 0x00FF_FFFF);
            let hi = fb.ins().ushr_imm(a, 25);
            let bit = fb.ins().ishl_imm(g, 7);
            let shifted = fb.ins().bor(hi, bit);
            let shifted = fb.ins().ishl_imm(shifted, 24);
            fb.ins().bor(keep, shifted)
        }
    };
    env.st32(core, at, a);
}

#[cfg(test)]
mod tests {
    use super::super::emit::tests::with_env;
    use super::*;
    use crate::core::uop::exec::h_fixed::kinds::ALU_OPS;
    use crate::core::uop::types::UopKind;

    #[test]
    fn the_inline_ops_are_alu_ops() {
        assert!(INLINE_OPS.iter().all(|o| ALU_OPS.contains(o)));
        let mut v = INLINE_OPS.to_vec();
        v.dedup();
        assert_eq!(v.len(), INLINE_OPS.len());
        assert_eq!(FAMILY, 32);
    }

    #[test]
    fn the_af_bit_is_the_handlers() {
        assert_eq!(AF, 1 << 10);
    }

    #[test]
    fn ops_outside_the_list_and_unsupported_conditions_are_declined() {
        let kinds = [
            (UopKind::xalu(0x09), 31),
            (UopKind::xalu(0x30), 31),
            (UopKind::xalu(0x63), 31),
            (UopKind::XMUL, 31),
            (UopKind::xalu(0x01), 9),
            (UopKind::xalu(0x01), 14),
            (UopKind::xalu(0x01), 15),
        ];
        for (k, c) in kinds {
            let declined = with_env(|env| {
                let u = Uop::new(k, 1, 0, 0, c);
                matches!(FixedInline.try_emit(env, &u), Inline::No)
            });
            assert!(declined, "{k:?} cond {c}");
        }
    }
}
