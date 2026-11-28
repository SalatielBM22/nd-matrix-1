//! Golden hashes of the emitted whole-pass AOT Rust text (`emit_whole_pass_rust_ev`) for a few
//! synthetic programs, so a refactor of the AOT lowering and emit code can prove the generated
//! text is byte-identical. The hashes were recorded on the commit before the AOT files were split
//! into modules (`docs/TECH_DEBT.md`); a change here means the emitted text changed.
use super::super::aot_lower::AotTier;
use super::super::support::core_with;
use super::super::Core;
use std::collections::BTreeMap;

/// `R0 = R0 + R1` (fixed, 3 parcels): a native op.
const ADD: [u16; 3] = [0x013e, 0x0000, 0x1312];

/// FNV-1a 64 of `text` (a stable, dependency-free hash).
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Every form the memory lowering knows, one instruction after the other (the parcels of
/// `aot_mem` `xfer_equals_the_interpreter_on_random_states`).
fn mem_program() -> Vec<u16> {
    let t3 = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4);
    let mut p = vec![t3, t3 | 0x20];
    for form in [
        &[0x9e08, 0x0c00][..],
        &[0x9208, 0x007a],
        &[0x9228, 0x0a88],
        &[0x6c7e, 0x10bf],
        &[0x6c3e, 0x10bf],
        &[0x6a3f, 0x218d, 0xa00f],
        &[0x9040, 0x0000, 0x0000],
        &[0x043e, 0x583f],
        &[0x043e, 0xe73f],
        &[0x1100, 0x0009, 0x2196],
        &[0x1000, 0x0009, 0x2196],
        &[0x0f0e, 0x3eb0, 0xf34d],
        &[0x0f50, 0x000c, 0x0f7c],
        &[0x0fa1, 0x0001],
        &[0x7a3e, 0x0480, 0x1001],
        &[0x703e, 0x933f],
        &[0x753e, 0x93bf],
        &[0x023e, 0x0032, 0x1fa0],
        &ADD,
    ] {
        p.extend_from_slice(form);
    }
    p
}

/// Every native form (`aot_state` `mixed_program`): immediates, float and fixed ALU, moves with
/// compute, a shift immediate, a multifunction and NOP: one native batch.
fn native_program() -> Vec<u16> {
    vec![
        0x0f0e, 0x3eb0, 0xf34d, 0x0180, 0x1ecc, 0x018d, 0xa4ce, 0x0188, 0x2be4, 0x018e, 0x3bbe,
        0xc8be, 0x0193, 0x0ebe, 0x703e, 0x030c, 0x4040, 0x01d9, 0x602e, 0x703f, 0x863f, 0x023e,
        0x0032, 0x1fa0, 0x018e, 0x000a, 0x0001,
    ]
}

/// Three ADDs, a delayed `JUMP`, its two delay slots and one more ADD (two blocks).
fn flow_program() -> Vec<u16> {
    let mut p = Vec::new();
    for _ in 0..3 {
        p.extend_from_slice(&ADD);
    }
    p.extend_from_slice(&[0x083e, 0x043f]);
    for _ in 0..3 {
        p.extend_from_slice(&ADD);
    }
    p
}

/// `DO (+3) UNTIL LCE` with a one-instruction body, then an ADD, a store, a `MODE1` write
/// (a guard cut) and another ADD.
fn loop_cut_program() -> Vec<u16> {
    let store = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4) | 0x20;
    let mut p = vec![0x0C00, 0x0480, 0x0003];
    p.extend_from_slice(&ADD);
    p.extend_from_slice(&ADD);
    p.push(store);
    p.extend_from_slice(&[0x0f74, 0x0000, 0x0000]);
    p.extend_from_slice(&ADD);
    p
}

/// The executed set of `program` run straight through from the entry pc (first pc a leader).
fn executed(c: &Core, parcels: usize) -> BTreeMap<u32, bool> {
    let (mut m, mut pc) = (BTreeMap::new(), c.pc);
    while ((pc - c.pc) as usize) < parcels {
        m.insert(pc, pc == c.pc);
        pc += c.fetch(pc).insn.len as u32;
    }
    m
}

/// Emitted text of `program` at `tier`, event-aware or not.
fn emit(program: &[u16], tier: AotTier, ev: bool) -> String {
    let c = core_with(program);
    let ex = executed(&c, program.len());
    c.emit_whole_pass_rust_ev(&ex, &[], tier, ev).unwrap()
}

/// `(name, program, tier, ev, byte length, FNV-1a 64)` of the pinned texts.
type Golden = (&'static str, fn() -> Vec<u16>, AotTier, bool, usize, u64);

const GOLDEN: &[Golden] = &[
    (
        "mem pe",
        mem_program,
        AotTier::Pe,
        false,
        9600,
        0x76cfe7619936c0e2,
    ),
    (
        "mem guarded",
        mem_program,
        AotTier::Guarded,
        false,
        9606,
        0xcc2bad45f02ccf8f,
    ),
    (
        "mem approx",
        mem_program,
        AotTier::Approx,
        false,
        9603,
        0x7b5043e3804020b5,
    ),
    (
        "mem pe ev",
        mem_program,
        AotTier::Pe,
        true,
        11186,
        0xbea9ee0e6883a2b0,
    ),
    (
        "native pe",
        native_program,
        AotTier::Pe,
        false,
        2424,
        0xb099f60e02996123,
    ),
    (
        "native guarded",
        native_program,
        AotTier::Guarded,
        false,
        2428,
        0xb7181268c5efc419,
    ),
    (
        "native approx",
        native_program,
        AotTier::Approx,
        false,
        2426,
        0x772341972dc459bb,
    ),
    (
        "native pe ev",
        native_program,
        AotTier::Pe,
        true,
        2524,
        0x4c8bce423b00470,
    ),
    (
        "flow pe",
        flow_program,
        AotTier::Pe,
        false,
        2978,
        0x2fa07dbad55cae58,
    ),
    (
        "flow guarded",
        flow_program,
        AotTier::Guarded,
        false,
        2984,
        0x1c0057e3740ad05,
    ),
    (
        "flow approx",
        flow_program,
        AotTier::Approx,
        false,
        2981,
        0x380038a31121eb8f,
    ),
    (
        "flow pe ev",
        flow_program,
        AotTier::Pe,
        true,
        3166,
        0x47f0cf9f19886e60,
    ),
    (
        "loop_cut pe",
        loop_cut_program,
        AotTier::Pe,
        false,
        4116,
        0xf521ca5a1f50939f,
    ),
    (
        "loop_cut guarded",
        loop_cut_program,
        AotTier::Guarded,
        false,
        4118,
        0x1f636f92e3e99e78,
    ),
    (
        "loop_cut approx",
        loop_cut_program,
        AotTier::Approx,
        false,
        4117,
        0x9d33a9ad8abce578,
    ),
    (
        "loop_cut pe ev",
        loop_cut_program,
        AotTier::Pe,
        true,
        4365,
        0xfa69a9a2949d9140,
    ),
];

#[test]
fn emitted_text_is_byte_identical_to_the_recorded_hashes() {
    for &(name, program, tier, ev, len, hash) in GOLDEN {
        let text = emit(&program(), tier, ev);
        assert_eq!(
            (text.len(), fnv1a(&text)),
            (len, hash),
            "{name}: {:#x}",
            fnv1a(&text)
        );
    }
}

#[test]
fn fnv1a_matches_its_published_test_vectors() {
    assert_eq!(fnv1a(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a("a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a("foobar"), 0x8594_4171_f739_67e8);
}
