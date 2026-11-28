//! Test fixtures shared by the `aot_whole` submodules.
use crate::core::Core;
use std::collections::BTreeMap;

/// `R0 = R0 + R1` (fixed, 3 parcels), as in `aot_state.rs`'s mixed program: a native op.
pub(super) const ADD: [u16; 3] = [0x013e, 0x0000, 0x1312];

/// The first `count` instructions from the entry pc as an executed set, the first one a leader.
pub(super) fn executed(c: &Core, count: usize) -> BTreeMap<u32, bool> {
    let mut m = BTreeMap::new();
    let mut pc = c.pc;
    for k in 0..count {
        m.insert(pc, k == 0);
        pc += c.fetch(pc).insn.len as u32;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::core_with;

    #[test]
    fn executed_walks_instruction_lengths_and_marks_only_the_entry_as_leader() {
        let mut p = ADD.to_vec();
        p.push(0x0001); // NOP, one parcel
        let c = core_with(&p);
        let m = executed(&c, 2);
        assert_eq!(
            m.into_iter().collect::<Vec<_>>(),
            [(c.pc, true), (c.pc + 3, false)]
        );
    }
}
