//! OWNER: W2-DRV (tests). The stale drain at the seam between the tier-1 slice and the
//! superblock driver: a store made by a `run_cached` slice into a page a trace was built from
//! must reach `SbState::on_stale` before the next dispatch, or the dead trace runs the old code.
//!
//! `Machine::run_cached` pops `Mem::stale_code` itself (`drop_stale_code`) without telling the
//! state, so the drain right after the slice is the only place the page is seen (mutant 660).

use super::cycle_tests::{compare, machine, state, CODE};
use crate::machine::sb::testgen::asm::{self, AL};
use crate::machine::sb::SbConfig;

/// A volatile page `V` (tier 1 only) calls a routine `T` on another page, patches `T` with a
/// tier-1 store and calls it again. `T` is hot from its first dispatch (`hot = 1`) and a slice is
/// one instruction, so the first call runs as a trace and the `str` runs in a `run_cached` slice.
/// The patch must be seen by the second call: only the drain after the slice drops the trace.
///
/// ```text
/// V+00 bl T ; V+04 str r3,[r2] ; V+08 bl T ; V+0c b .        T: add r0,r0,#1 ; bx lr
/// ```
pub(super) fn a_tier_one_store_into_a_traced_page_drops_the_trace_before_the_next_dispatch() {
    let t = CODE + 0x1000;
    let mut words = vec![0u32; 0x402];
    words[0] = asm::branch(AL, true, CODE, t);
    words[1] = asm::str(3, 2, 0);
    words[2] = asm::branch(AL, true, CODE + 8, t);
    words[3] = asm::branch(AL, false, CODE + 12, CODE + 12);
    words[0x400] = asm::add_imm(false, 0, 0, 1);
    words[0x401] = asm::bx(AL, 14);
    let (mut a, mut b) = (machine(&words), machine(&words));
    for m in [&mut a, &mut b] {
        (m.cpu.r[2], m.cpu.r[3]) = (t, asm::add_imm(false, 0, 0, 10));
    }
    let cfg = SbConfig {
        hot: 1,
        slice: 1,
        ..SbConfig::on()
    };
    let mut sb = state(cfg);
    sb.cache.mark_volatile(CODE >> 12);
    compare(&mut a, &mut b, &mut sb, 20);
    assert_eq!(b.cpu.r[0], 11, "call 1 ran the old word, call 2 the patch");
    assert!(sb.stats.enters >= 1, "T ran as a trace: {:?}", sb.stats);
    assert!(
        sb.stats.dropped >= 1,
        "the slice's store dropped the trace of T: {:?}",
        sb.stats
    );
}

#[test]
fn a_tier_one_store_into_a_traced_page_is_seen_by_the_next_dispatch() {
    a_tier_one_store_into_a_traced_page_drops_the_trace_before_the_next_dispatch();
}
