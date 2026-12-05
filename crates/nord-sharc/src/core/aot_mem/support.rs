//! Test fixture of the `aot_mem` submodules: runs one instruction on the interpreter and through
//! [`Core::aot_xfer`] on identical random states and compares everything.
use super::super::aot_native::Kern;
use super::super::aot_pe::pe_supports;
use super::super::decode_cache::{ComputeOp, DecodedOp};
use super::super::support::core_at_zero;
use super::MemXfer;
use crate::core::Core;

thread_local! {
    static OP: std::cell::Cell<Option<ComputeOp>> = const { std::cell::Cell::new(None) };
}

/// Stand-in for a generated `kN` function.
fn kernel(core: &mut Core) {
    core.aot_pe_both(OP.with(|o| o.get()).unwrap(), Kern::Exact);
}

/// Runs `parcels` on the interpreter and through `aot_xfer` on identical random states and
/// compares everything, in scalar and SIMD mode.
pub(super) fn same_as_interpreter(parcels: &[u16], what: &str) {
    for (simd, plus) in [(false, false), (true, false), (false, true), (true, true)] {
        for seed in 1..24u32 {
            let mut a = core_at_zero(parcels);
            let mut b = core_at_zero(parcels);
            let mut x;
            for c in [&mut a, &mut b] {
                c.sharc_plus = plus;
                x = seed.wrapping_mul(0x9E37_79B9) | 1;
                let mut rnd = || {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    x
                };
                for k in 0..16 {
                    c.r[k] = rnd();
                    c.s[k] = rnd();
                    c.i[k] = 0x9_1000 + (rnd() & 0xFF);
                    c.m[k] = rnd() & 7;
                    c.l[k] = if rnd() & 3 == 0 { 0x20 } else { 0 };
                    c.b[k] = c.i[k] & !0xF;
                }
                for k in 0..0x300 {
                    c.dm_write(0x9_1000 + k, rnd()).unwrap();
                    c.dm_write(0x9_2000 + k, rnd()).unwrap();
                }
                if simd {
                    c.mode1 |= 1 << 21;
                }
                if seed & 4 != 0 {
                    c.mode1 |= 1 << 23 | 1 << 22; // broadcast loads on I1 / I9
                    c.mode1 |= 1 << 24; // CBUFEN
                }
            }
            let d = a.fetch(0);
            let m = MemXfer::from_insn(&d.insn, d.w)
                .or_else(|| MemXfer::from_decoded(&DecodedOp::from_insn(0, &d.insn, d.w), d.w))
                .unwrap_or_else(|| panic!("{what}: not lowered"));
            assert_eq!(a.step(), Ok(()), "{what}");
            // the generated kernel of the op, when the native `Pe` models it
            let fast = m.compute.filter(|&c| pe_supports(c)).map(|c| {
                OP.with(|o| o.set(Some(c)));
                kernel as fn(&mut Core)
            });
            b.aot_xfer(&m, 0, fast).unwrap();
            b.pc = a.pc;
            b.steps = a.steps;
            // what the block tail does after every step (`aot_tail`)
            if b.cb_wrap.get() != 0 {
                b.latch_cb_overflow();
            }
            assert_eq!(
                a.state_mismatch(&b),
                None,
                "{what} simd {simd} plus {plus} seed {seed}"
            );
            for k in 0..0x300 {
                for base in [0x9_1000u32, 0x9_2000] {
                    assert_eq!(
                        a.dm_read(base + k),
                        b.dm_read(base + k),
                        "{what} word {k:#x}"
                    );
                }
            }
        }
    }
}

/// Every memory form (`exec.rs`): loads and stores of types 3c, 15b, 4, 4a, 16a and 14a.
fn memory_forms() -> Vec<(Vec<u16>, &'static str)> {
    // R0 = DM(I2, M2) post-modify (type 3c) and the store form
    let p = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4);
    vec![
        (vec![p], "T3c load"),
        (vec![p | 0x20], "T3c store"),
        // I8 = DM(0, I7) (type 15b) and PM form; R0 = DM(-6, I1)
        (vec![0x9e08, 0x0c00], "T15b ureg"),
        (vec![0x9208, 0x007a], "T15b offset"),
        (vec![0x9228, 0x0a88], "T15b pm"),
        // R1 = DM(I6, 2) post-modify immediate (type 4b) and pre-modify
        (vec![0x6c7e, 0x10bf], "T4 post"),
        (vec![0x6c3e, 0x10bf], "T4 pre"),
        // F0 = FLOAT R0 BY R15, R3 = DM(-28, I5) (type 4a with compute)
        (vec![0x6a3f, 0x218d, 0xa00f], "T4a compute"),
        // DM(I0, M1) = 0x...: type 16a
        (vec![0x9040, 0x0000, 0x0000], "T16a imm"),
        // type 14a direct: DM(0x92196) = R0
        (vec![0x1100, 0x0009, 0x2196], "T14a store"),
        (vec![0x1000, 0x0009, 0x2196], "T14a load"),
    ]
}

/// Every register form (`regform.rs`): MODIFY (type 7b), immediates (data, M, S), swap with
/// compute, moves, shift, compute.
fn register_forms() -> Vec<(Vec<u16>, &'static str)> {
    vec![
        (vec![0x043e, 0x583f], "T7b modify"),
        (vec![0x043e, 0xe73f], "T7b dst xor"),
        // `i7 = modify(i6, m4)`-like: the SHARC+ overflow flag belongs to the destination I7
        (vec![0x043f, 0xa13f], "T7b modify into I7"),
        (vec![0x0f0e, 0x3eb0, 0xf34d], "T17 R14"),
        (vec![0x0f50, 0x000c, 0x0f7c], "T17 S0"),
        (vec![0x0fa1, 0x0001], "T17b M1"),
        (vec![0x7a3e, 0x0480, 0x1001], "T5a swap + compute"),
        (vec![0x703e, 0x933f], "T5 M6 = R1"),
        (vec![0x753e, 0x93bf], "T5 M7 = S1"),
        (vec![0x023e, 0x0032, 0x1fa0], "T6n R10 = BTGL R0 BY 31"),
        (vec![0x013e, 0x0000, 0x1312], "T2 R3 = R1 + R2"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xfer_equals_the_interpreter_on_random_states() {
        for (parcels, what) in memory_forms().into_iter().chain(register_forms()) {
            same_as_interpreter(&parcels, what);
        }
    }

    #[test]
    fn the_fixture_accepts_a_form_that_is_lowered_and_rejects_one_that_is_not() {
        same_as_interpreter(&[0x0fa1, 0x0001], "T17b M1");
        let c = core_at_zero(&[0x0001]);
        let d = c.fetch(0);
        assert!(
            MemXfer::from_insn(&d.insn, d.w).is_none(),
            "a NOP is no memory form"
        );
    }
}
