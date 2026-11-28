//! Condition codes as IR: `Core::cond_for` for the codes whose inputs are plain scalar fields.
//!
//! OWNER: W5-NMOVE. The code table is `condition.rs`; this file reproduces the arms that read
//! only the six ALU flags, the shifter flags, `TF`, ASTAT bits 6, 7 and 10 and `MODE1.ALUSAT`:
//! `EQ` (0), `LT` (1), `LE` (2), `AC` (3), `AV` (4), `MV` (5), `MS` (6), `SV` (7), `SZ` (8), `TF` (13)
//! and the negations of those (16 + code). The flag pins (9 to 12), `SF` (14) and `NOT LCE`
//! (15) read the bit FIFO, the loop stack or the pin state, so they stay with the handler
//! ([`supported`] is false: the emitter declines the uop). `31` (TRUE) is the caller's.
use super::ctx::{
    CORE_ASTAT, CORE_FLAGS, CORE_FLAGS_Y, CORE_MODE1, FLAG_AC, FLAG_AN, FLAG_AV, FLAG_AZ, FLAG_SV,
    FLAG_SZ, FLAG_TF,
};
use super::emit::Env;
use super::mutant::{on, NMutant};
use cranelift_codegen::ir::{InstBuilder, Value};

/// ALUSAT in MODE1. VERIFIED: `float::MODE1_ALUSAT`, checked by `the_alusat_bit_is_the_cores`.
const ALUSAT_SHIFT: u32 = 13;

/// Whether condition code `c` (0..=31) can be evaluated inline.
pub(crate) const fn supported(c: u32) -> bool {
    match c & 31 {
        31 => true,
        c @ 0..=30 => matches!(c & 15, 0..=8 | 13),
        _ => false,
    }
}

/// The `i8` truth value of condition `c` on PEx (`y` false) or PEy; `c` must be [`supported`] and
/// not 31. Reads the state at the point of the call.
pub(crate) fn value(env: &mut Env<'_, '_>, y: bool, c: u32) -> Value {
    debug_assert!(supported(c) && c != 31);
    let (flags, astat) = if y {
        (CORE_FLAGS_Y, CORE_ASTAT + 4)
    } else {
        (CORE_FLAGS, CORE_ASTAT)
    };
    let core = env.core;
    let flag = |env: &mut Env<'_, '_>, off: usize| env.ld_bool(core, flags + off);
    let base = match c & 15 {
        0 => flag(env, FLAG_AZ),
        3 => flag(env, FLAG_AC),
        4 => flag(env, FLAG_AV),
        7 => flag(env, FLAG_SV),
        8 => flag(env, FLAG_SZ),
        13 => flag(env, FLAG_TF),
        n @ (5 | 6) => {
            let a = env.ld32(core, astat);
            // MV is ASTAT bit 7, MS bit 6 (`condition.rs`)
            let b = env.fb.ins().ushr_imm(a, if n == 5 { 7 } else { 6 });
            env.fb.ins().band_imm(b, 1)
        }
        n => {
            // LT (1) and LE (2): AF and ALUSAT change which flags decide
            let an = flag(env, FLAG_AN);
            let av = flag(env, FLAG_AV);
            let az = flag(env, FLAG_AZ);
            let a = env.ld32(core, astat);
            let af = env.fb.ins().ushr_imm(a, 10);
            let af = env.fb.ins().band_imm(af, 1);
            let m = env.ld32(core, CORE_MODE1);
            let sat = env.fb.ins().ushr_imm(m, i64::from(ALUSAT_SHIFT));
            let sat = env.fb.ins().band_imm(sat, 1);
            let xor = env.fb.ins().bxor(an, av);
            if n == 1 {
                let naz = env.fb.ins().bxor_imm(az, 1);
                let t_af = env.fb.ins().band(an, naz);
                let inner = env.fb.ins().select(sat, an, xor);
                env.fb.ins().select(af, t_af, inner)
            } else {
                let either = if on(NMutant::LeIgnoresAlusat) {
                    af
                } else {
                    env.fb.ins().bor(af, sat)
                };
                let pick = env.fb.ins().select(either, an, xor);
                env.fb.ins().bor(pick, az)
            }
        }
    };
    let v = if c >= 16 {
        env.fb.ins().bxor_imm(base, 1)
    } else {
        base
    };
    env.i2b(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_supported_codes_are_the_scalar_ones_and_their_negations() {
        let yes: Vec<u32> = (0..32).filter(|c| supported(*c)).collect();
        assert_eq!(
            yes,
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 16, 17, 18, 19, 20, 21, 22, 23, 24, 29, 31]
        );
    }

    #[test]
    fn the_alusat_bit_is_the_cores() {
        assert_eq!(1u32 << ALUSAT_SHIFT, crate::core::float::MODE1_ALUSAT);
    }
}
