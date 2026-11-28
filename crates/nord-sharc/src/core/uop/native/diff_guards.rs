//! Directed tests of the guards of the inline bodies, one planted fault each.
//!
//! OWNER: W5-NMOVE (test build only). `diff_move` and `diff_fixed` draw random states; a guard
//! whose failing states are rare there (the PEy word at `addr + 1` leaving the window, a store on a
//! marked code page beyond the decoded code, `RF_SMC` already set, a circular `MODIFY`, `LE`
//! under ALUSAT) is aimed at here with a state that makes it the only thing between the inline
//! body and a wrong result, and its mutant (`mutant.rs`) must be seen. Several of these faults
//! leave the registers alone and show only in what the engine did (exit counts, `smc`, the
//! invalidation state), which `diff::run_case` compares between Tier 1 and native.
use super::diff::{collect_cases, run_case, Case, Outcome};
use super::diff_move::{dag_data, dag_wrapping};
use super::inline_move::store_plain;
use super::mutant::NMutant;
use super::probe::Probe;
use super::sieve::pool;
use super::{FAM_FIXED, FAM_FLOW, FAM_MOVE};
use crate::core::uop::exec::h_flow::enc;
use crate::core::uop::run::RF_SMC;
use crate::core::uop::verify::gen::{random_program_from, Rng, CODE_PC};
use crate::core::Core;
use std::cell::Cell;

/// The store kinds of the R and S classes (`xfer_kind(true, mode, class)`).
fn writes(k: u16) -> bool {
    (0x30F..0x31E).contains(&k) && k % 3 != 2
}

/// All transfer kinds of the R and S classes.
fn transfers(k: u16) -> bool {
    (0x300..0x31E).contains(&k) && k % 3 != 2
}

/// `n` cases of 1 to 5 instructions from `pool`, SIMD on, run in short slices.
fn cases(
    pool: &[&'static [u16]],
    prep: super::diff::Prep,
    post: Option<super::diff::Prep>,
    seed0: u64,
    n: u32,
    m: Option<NMutant>,
) -> Vec<Outcome> {
    collect_cases(
        (0..n).map(|k| {
            let seed = seed0 + u64::from(k);
            let mut rng = Rng::new(seed);
            let count = 1 + rng.below(5) as usize;
            let p = random_program_from(&mut rng, pool, count);
            let steps = count as u64 + 3;
            let mut c = Case::new(p, seed, true, FAM_MOVE | FAM_FIXED, steps).sliced(steps, 4);
            (c.prep, c.post, c.mutant) = (Some(prep), post, m);
            run_case(&c)
        }),
        m.is_some(),
    )
}

fn all_equal(outs: &[Outcome]) {
    if let Some(o) = outs.iter().find(|o| o.diff.is_some()) {
        panic!("{o:?}");
    }
}

fn caught(outs: &[Outcome], m: NMutant) {
    assert!(
        outs.iter().any(|o| o.diff.is_some()),
        "{m:?} was not caught in {} cases",
        outs.len()
    );
}

/// Every index at an edge of the SRAM window, so that `addr` or `addr + 1` leaves it.
fn edges(c: &mut Core, rng: &mut Rng) {
    dag_data(c, rng);
    for k in 0..16 {
        c.i[k] = rng.pick(&[0xF_FFFF, 0xF_FFFE, 0x8_FFFF, 0x9_0000, 0x9_0001]);
        (c.l[k], c.m[k]) = (0, rng.pick(&[0, 1, u32::MAX]));
    }
    (c.watch_len, c.rwatch_on) = (0, false);
    // the short-word alias just past the window, which the handler reads for `0x10_0000`
    let _ = c.dm_write(0x10_0000, 0x1234);
}

#[test]
fn simd_accesses_at_the_window_edges_take_the_handler() {
    let p = pool(transfers);
    let outs = cases(&p, edges, None, 0xE10_0000, 200, None);
    all_equal(&outs);
    assert!(outs.iter().map(|o| o.native.fallbacks).sum::<u64>() > 0);
    let m = NMutant::SimdTwinWindowLoose;
    caught(&cases(&p, edges, None, 0xE10_0000, 200, Some(m)), m);
}

/// A clean `addr` whose PEy word `addr + 1` is watched.
fn twin_watched(c: &mut Core, rng: &mut Rng) {
    dag_data(c, rng);
    for k in 0..16 {
        (c.i[k], c.l[k], c.m[k]) = (0x9_2000, 0, 0);
    }
    (c.watch, c.watch_len, c.rwatch_on) = (0x9_2001, 1, false);
}

#[test]
fn a_simd_store_whose_twin_word_is_watched_takes_the_handler() {
    let p = pool(writes);
    all_equal(&cases(&p, twin_watched, None, 0xE20_0000, 100, None));
    let m = NMutant::SimdStoreTwinUnchecked;
    caught(&cases(&p, twin_watched, None, 0xE20_0000, 100, Some(m)), m);
}

/// Indices on the page of the translated code, beyond the last decoded instruction: only the
/// bitmap of marked pages says that a store there is a store into code.
fn beyond_the_code(c: &mut Core, rng: &mut Rng) {
    dag_data(c, rng);
    for k in 0..16 {
        (c.i[k], c.l[k], c.m[k]) = (CODE_PC / 2 + 0x30 + rng.below(8), 0, 1);
    }
    (c.watch_len, c.rwatch_on) = (0, false);
}

#[test]
fn a_store_on_a_marked_page_beyond_the_decoded_code_takes_the_handler() {
    let p = pool(writes);
    let outs = cases(&p, beyond_the_code, None, 0xE30_0000, 100, None);
    all_equal(&outs);
    assert!(
        outs.iter().map(|o| o.t1.smc).sum::<u64>() > 0,
        "no store reported code"
    );
    let m = NMutant::StoreSkipsPageBit;
    caught(
        &cases(&p, beyond_the_code, None, 0xE30_0000, 100, Some(m)),
        m,
    );
}

/// `RF_SMC` set when the first block is entered (the arm resets the flag, so after it).
fn smc_already_set(c: &mut Core, _: &mut Rng) {
    c.uop_run.flags |= RF_SMC;
}

#[test]
fn a_store_with_the_smc_flag_already_set_takes_the_handler() {
    let p = pool(writes);
    all_equal(&cases(
        &p,
        dag_data,
        Some(smc_already_set),
        0xE40_0000,
        100,
        None,
    ));
    let m = NMutant::StoreSkipsSmcFlag;
    caught(
        &cases(
            &p,
            dag_data,
            Some(smc_already_set),
            0xE40_0000,
            100,
            Some(m),
        ),
        m,
    );
}

/// Encodings of `Id = MODIFY(Is, Mm)` (type 7b, 32 bits), `Id = MODIFY(Is, <imm>)` and
/// `Id = BITREV(Is, <imm>)` (type 19a, 48 bits): the census holds none of them, so they are built
/// from the field layout of `aot_mem/decode.rs` (7b) and `Core::exec_modify_imm` (19a), and each
/// is checked to lower to the uop it is meant for.
fn modify_pool() -> Vec<&'static [u16]> {
    use crate::core::uop::exec::h_move::layout::{BITREV_IMM, MODIFY, MODIFY_IMM};
    let mut rng = Rng::new(0x1D);
    let mut v: Vec<Vec<u16>> = Vec::new();
    for _ in 0..60 {
        let (src, m, x, bank) = (
            rng.below(8) as u64,
            rng.below(8) as u64,
            rng.below(8) as u64,
            rng.below(2) as u64,
        );
        // T7b: base word 043e 583f, source 34..32 .. fields at 32..24, bank bit 38
        let w = (0x043e_583f_0000u64 & !(0x1FF << 24) & !(1 << 38))
            | (src << 30 | m << 27 | x << 24)
            | bank << 38;
        v.push(vec![(w >> 32) as u16, (w >> 16) as u16]);
        // T19a: 16 00 .. with the bit-reverse flag at 39, bank at 38, dst ^ src at 37..35
        let any = rng.next_u32();
        let data = u64::from(rng.pick(&[0, 1, 2, 4, 0x28, 0xFFFF_FFFF, 0xFFFF_FFFC, any]));
        let rev = rng.below(2) as u64;
        let w = 0x16u64 << 40 | rev << 39 | bank << 38 | x << 35 | src << 32 | data;
        v.push(vec![(w >> 32) as u16, (w >> 16) as u16, w as u16]);
    }
    let leaked: Vec<&'static [u16]> = v
        .into_iter()
        .map(|p| &*Box::leak(p.into_boxed_slice()))
        .collect();
    for p in &leaked {
        let mut c = crate::core::uop::verify::gen::core_with_code(p);
        c.enable_uop(Default::default(), &[(CODE_PC, CODE_PC + p.len() as u32)])
            .unwrap();
        let ks: Vec<u16> = c
            .uop
            .as_deref()
            .unwrap()
            .arena
            .iter()
            .map(|u| u.h)
            .collect();
        assert!(
            ks.iter()
                .any(|k| [MODIFY.0, MODIFY_IMM.0, BITREV_IMM.0].contains(k)),
            "{p:04x?} lowers to {ks:x?}"
        );
    }
    leaked
}

#[test]
fn modify_and_bitrev_equal_the_interpreter_linear_and_circular() {
    let p = modify_pool();
    all_equal(&cases(&p, dag_data, None, 0xE50_0000, 150, None));
    let outs = cases(&p, dag_wrapping, None, 0xE51_0000, 150, None);
    all_equal(&outs);
    assert!(outs.iter().map(|o| o.native.inline_uops).sum::<u64>() > 0);
    assert!(
        outs.iter().map(|o| o.native.fallbacks).sum::<u64>() > 0,
        "no live buffer reached the guard"
    );
}

#[test]
fn modify_with_a_live_circular_buffer_takes_the_handler() {
    let p = modify_pool();
    let m = NMutant::ModifyIgnoresCircular;
    caught(&cases(&p, dag_wrapping, None, 0xE51_0000, 150, Some(m)), m);
}

thread_local! {
    /// AZ AN AV AF ALUSAT of the case in progress, bits 0 to 4.
    static BITS: Cell<u32> = const { Cell::new(0) };
}

fn flags_from_bits(c: &mut Core, _: &mut Rng) {
    let b = BITS.with(Cell::get);
    (c.flags.az, c.flags.an, c.flags.av) = (b & 1 != 0, b & 2 != 0, b & 4 != 0);
    c.sys.astat_extra[0] = (b >> 3 & 1) << 10;
    c.mode1 = c.mode1 & !crate::core::float::MODE1_ALUSAT | (b >> 4 & 1) << 13;
}

/// `IF cond JUMP` over two NOPs, for every flag combination that LT and LE read.
fn lt_le(m: Option<NMutant>) -> Vec<Outcome> {
    let mut outs = Vec::new();
    for cond in [1u8, 2, 17, 18] {
        for bits in 0..32 {
            BITS.with(|b| b.set(bits));
            let mut p = enc::jump(cond, CODE_PC + 5, false, false);
            p.extend([0x0001; 3]);
            let mut c = Case::new(p, 7, false, FAM_FLOW, 6);
            c.prep = Some(flags_from_bits);
            c.mutant = m;
            let o = run_case(&c);
            let found = o.diff.is_some();
            outs.push(o);
            if m.is_some() && found {
                return outs;
            }
        }
    }
    outs
}

#[test]
fn lt_and_le_follow_af_and_alusat_in_every_combination() {
    let outs = lt_le(None);
    all_equal(&outs);
    assert!(outs.iter().map(|o| o.native.inline_uops).sum::<u64>() >= 128);
    caught(
        &lt_le(Some(NMutant::LeIgnoresAlusat)),
        NMutant::LeIgnoresAlusat,
    );
}

/// Where the interpreter-only code sits: far enough from the translated code for another page.
const FAR: u32 = 0x400;

/// Indices on the words of the far code, and the pc there: the interpreter runs it first, so its
/// instructions are in the decode cache and the extent `sram_code_nw_lo..=hi` covers them, on a
/// page the engine never marked.
fn into_interpreted_code(c: &mut Core, rng: &mut Rng) {
    dag_data(c, rng);
    for k in 0..16 {
        (c.i[k], c.l[k], c.m[k]) = ((CODE_PC + FAR) / 2 + (k as u32 % 3), 0, 0);
    }
    c.pc = CODE_PC + FAR;
    (c.watch_len, c.rwatch_on) = (0, false);
}

/// Stores in translated code A, a jump to B (interpreter only), B, a jump back.
fn two_regions(seed: u64) -> Case {
    use super::diff_fixed::alu_insn;
    let mut rng = Rng::new(seed);
    let w = pool(writes);
    let mut p = random_program_from(&mut rng, &w, 3);
    p.extend(enc::jump(31, CODE_PC + FAR, false, false));
    let a_len = p.len() as u32;
    p.resize(FAR as usize, 0x0001);
    for _ in 0..3 {
        p.extend(alu_insn(&mut rng, 0x41));
    }
    p.extend(enc::jump(31, CODE_PC, false, false));
    let mut c = Case::new(p, seed, false, FAM_MOVE | FAM_FIXED | FAM_FLOW, 40).sliced(40, 6);
    c.prep = Some(into_interpreted_code);
    c.translate_len = Some(a_len);
    c
}

#[test]
fn a_store_into_code_only_the_interpreter_ran_takes_the_handler() {
    let run = |m: Option<NMutant>| -> Vec<Outcome> {
        collect_cases(
            (0..60).map(|k| {
                let mut c = two_regions(0xE60_0000 + k);
                c.mutant = m;
                run_case(&c)
            }),
            m.is_some(),
        )
    };
    let outs = run(None);
    all_equal(&outs);
    assert!(outs.iter().map(|o| o.native.fallbacks).sum::<u64>() > 0);
    let m = NMutant::StoreSkipsNwRange;
    caught(&run(Some(m)), m);
}
