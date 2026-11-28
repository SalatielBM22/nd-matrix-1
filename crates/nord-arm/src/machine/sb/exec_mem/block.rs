//! OWNER: W1-XMEM. The block-transfer arms `LDM` and `STM` (split from `exec_mem.rs`, which keeps
//! its sites 359..=361 here). Semantics are those documented in `exec_mem.rs`: the address range is
//! computed once ([`block_span`]), registers are accessed in ascending order, an `STM` writes the
//! base back after the store of its lowest register, an `LDM` skips the write-back when the base is
//! in the list.

use super::{mutant, publish_pc, F_P, F_U, F_WB};
use crate::machine::sb::bus::SbBus;
use crate::machine::sb::uop::Uop;

/// The one address computation of a block transfer of `n` registers from `base`: the lowest
/// address accessed and the written-back base. `flags` carries U and P (IA, IB, DA, DB).
#[inline(always)]
fn block_span(base: u32, flags: u8, n: u32) -> (u32, u32) {
    let bytes = 4 * n;
    let up = flags & F_U != 0;
    let low = match (up, flags & F_P != 0) {
        (true, false) => base,
        (true, true) => base.wrapping_add(4),
        (false, false) => base.wrapping_sub(bytes).wrapping_add(4),
        (false, true) if mutant(361) => base.wrapping_sub(bytes).wrapping_sub(4),
        (false, true) => base.wrapping_sub(bytes),
    };
    let wb_val = if up {
        base.wrapping_add(bytes)
    } else {
        base.wrapping_sub(bytes)
    };
    (low, wb_val)
}

/// `ldm` / `stm` (S = 0, no `r15` in the list).
pub(in crate::machine::sb) fn block<B: SbBus, const LOAD: bool>(
    r: &mut [u32; 16],
    bus: &mut B,
    u: &Uop,
) {
    let rn = u.rn as usize;
    let list = u.imm;
    debug_assert!(
        rn != 15 && list >> 15 == 0,
        "I2: no uop but GENERIC*/EXIT* names r15"
    );
    debug_assert_eq!(
        u32::from(u.sh),
        list.count_ones(),
        "sh is the popcount of the list"
    );
    let (low, wb_val) = block_span(r[rn], u.rs, u32::from(u.sh));
    let wb = u.rs & F_WB != 0;
    publish_pc(bus, u);
    let (mut addr, mut rest) = (low, list);
    if LOAD {
        while rest != 0 {
            let i = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            r[i] = bus.read32(addr & !3);
            addr = addr.wrapping_add(4);
        }
        if wb && (list >> rn & 1 == 0 || mutant(360)) {
            r[rn] = wb_val;
        }
    } else {
        let first = list.trailing_zeros(); // 32 for an empty list: never a register index
        while rest != 0 {
            let i = rest.trailing_zeros();
            rest &= rest - 1;
            bus.write32(addr & !3, r[i as usize]);
            addr = addr.wrapping_add(4);
            if wb && (if mutant(359) { rest == 0 } else { i == first }) {
                r[rn] = wb_val;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_span_covers_the_four_addressing_modes_and_the_written_back_base() {
        // three registers from 0x1000: IA 1000.., IB 1004.., DA 0ff8.., DB 0ff4..
        assert_eq!(block_span(0x1000, F_U, 3), (0x1000, 0x100C));
        assert_eq!(block_span(0x1000, F_U | F_P, 3), (0x1004, 0x100C));
        assert_eq!(block_span(0x1000, 0, 3), (0x0FF8, 0x0FF4));
        assert_eq!(block_span(0x1000, F_P, 3), (0x0FF4, 0x0FF4));
        assert_eq!(F_WB, 4);
    }
}
