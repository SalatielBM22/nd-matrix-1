//! The store guard and the flag constants of the inline bodies against the Rust they reproduce.
//!
//! OWNER: W5-NMOVE (test build only). The guard is compiled alone ([`Probe`]) and called on core
//! states against `exec::mem::wr_plain`; the constants whose originals are private to the handler
//! or DAG module are compared through their effect.
use super::inline_move::store_plain;
use super::mutant::{self, NMutant};
use super::probe::Probe;
use crate::core::uop::run::RF_SMC;
use crate::core::uop::verify::gen::{Rng, CODE_PC};
use crate::core::Core;

/// The store guard of the inline body against `exec::mem::wr_plain` for every code page: the
/// page and word index arithmetic is tested at all 4,096 pages, with the window, watch, decode
/// extent, JIT and `RF_SMC` conditions each switched on in turn.
#[test]
fn the_store_guard_equals_the_interpreter_side_check_for_every_code_page() {
    use crate::core::uop::exec::mem::{in_sram_window, wr_plain};
    use crate::core::uop::run::{CODE_BASE, CODE_PAGES};
    use crate::core::uop::types::PAGE_SHIFT;
    let probe = Probe::new(|env, addr| {
        let ok = store_plain(env, addr);
        env.b2i(ok)
    });
    let mut c = Core::new(&[]);
    let mut rng = Rng::new(99);
    let mut checked = 0;
    for page in 0..CODE_PAGES as u32 {
        // one marked page, and an address in it, in the one before and in the one after
        c.uop_run.code_pages.bits.fill(0);
        let lo = CODE_BASE + (page << PAGE_SHIFT);
        c.uop_run.code_pages.set_range(lo, lo + 1);
        for first_short in [lo, lo.wrapping_sub(1), lo + (1 << PAGE_SHIFT), lo + 77] {
            let addr = first_short / 2;
            if !in_sram_window(addr) {
                continue;
            }
            // watch and decode extent far away, so the page is the only reason
            (c.watch, c.watch_len) = (0, 0);
            (c.sram_code_nw_lo, c.sram_code_nw_hi) = (u32::MAX, 0);
            let want = wr_plain(&c, addr);
            assert_eq!(
                probe.call(&mut c, addr) != 0,
                want,
                "page {page:#x} addr {addr:#x}"
            );
            checked += 1;
        }
    }
    assert!(checked > 12_000, "{checked}");
    // the other conditions, on a page that is not marked
    c.uop_run.code_pages.bits.fill(0);
    for _ in 0..2000 {
        let addr = 0x9_0000 + rng.below(0x7_0000);
        (c.watch, c.watch_len) = (0x9_0000 + rng.below(0x7_0000), rng.below(4));
        let (lo, hi) = (rng.below(0x10_0000), rng.below(0x10_0000));
        (c.sram_code_nw_lo, c.sram_code_nw_hi) = (lo, hi);
        c.uop_run.flags = rng.below(2);
        let want =
            wr_plain(&c, addr) && !(addr >= lo && addr <= hi) && c.uop_run.flags & RF_SMC == 0;
        assert_eq!(probe.call(&mut c, addr) != 0, want, "addr {addr:#x}");
    }
}

/// The store guard at and around both ends of the decode extent `sram_code_nw_lo..=hi`, with no
/// page marked, no watch and `RF_SMC` clear: only the extent decides. `Err` names the first
/// address the guard got wrong. The random check above never lands on an end.
fn extent_ends(m: Option<NMutant>) -> Result<(), String> {
    let build = || {
        Probe::new(|env, addr| {
            let ok = store_plain(env, addr);
            env.b2i(ok)
        })
    };
    let probe = match m {
        Some(m) => mutant::with(m, build),
        None => build(),
    };
    let (lo, hi) = (0x9_3000, 0x9_3010);
    let mut c = Core::new(&[]);
    (c.sram_code_nw_lo, c.sram_code_nw_hi) = (lo, hi);
    for (addr, plain) in [
        (lo - 1, true),
        (lo, false),
        (lo + 1, false),
        (hi - 1, false),
        (hi, false),
        (hi + 1, true),
    ] {
        let got = probe.call(&mut c, addr) != 0;
        if got != plain {
            return Err(format!("addr {addr:#x} in {lo:#x}..={hi:#x}: plain {got}"));
        }
    }
    Ok(())
}

#[test]
fn the_decode_extent_holds_both_of_its_ends() {
    extent_ends(None).unwrap();
}

#[test]
fn an_extent_that_leaves_out_either_end_is_caught() {
    for m in [NMutant::StoreNwRangeLoOpen, NMutant::StoreNwRangeHiOpen] {
        assert!(extent_ends(Some(m)).is_err(), "{m:?} was not caught");
    }
}

#[test]
fn the_af_and_bit_reverse_constants_are_the_handlers_and_the_dags() {
    use crate::core::uop::hot::UopHot;
    use crate::core::uop::types::{Uop, UopCtx, UopKind};
    // AF: a fixed ALU op clears exactly bit 10 of the ASTAT extras
    let mut c = Core::new(&[]);
    c.sys.astat_extra[0] = 0xFFFF_FFFF;
    let u = Uop::new(
        UopKind::xalu(0x21),
        1,
        CODE_PC,
        crate::core::uop::exec::h_fixed::kinds::word(0x21, 3, 1, 1),
        31,
    );
    let steps = c.steps;
    let mut ctx = UopCtx::new(&mut c, steps, 4);
    let table = UopHot::handler_table();
    // SAFETY: `ctx.core` is the only live reference to the core during the call.
    unsafe { table[usize::from(u.h)](&mut ctx, &u) };
    assert_eq!(c.sys.astat_extra[0], !(1u32 << 10));
    assert_eq!(super::inline_fixed::AF, 1 << 10);
    // BR0 (I0) and BR8 (I8): the address of a post-modify access is reversed
    let mut d = Core::new(&[]);
    for (bit, ii) in [(super::inline_move::BR0, 0), (super::inline_move::BR8, 8)] {
        d.mode1 = bit;
        assert_eq!(d.dag_out(ii, 0x9_1234), 0x9_1234u32.reverse_bits(), "I{ii}");
        d.mode1 = 0;
        assert_eq!(d.dag_out(ii, 0x9_1234), 0x9_1234);
    }
    d.mode1 = super::inline_move::BR0;
    assert_eq!(d.dag_out(8, 5), 5, "BR0 does not reverse I8");
}
