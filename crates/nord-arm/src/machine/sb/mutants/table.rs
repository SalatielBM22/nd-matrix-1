//! OWNER: W3-VERIF. The data of the central registry, split from `mutants.rs` to keep both small.

/// `(id, one-line description)` of every registered mutant, sorted by id; the owner is
/// [`super::block_of`]. Every id has a site in the code (`mutant(<id>)`, `is_active(<id>)`, `pick(<id>`
/// or `m(<id>)`), is listed in its owner's own table, and is killed by a named suite: the whole
/// contract is the `registry` tests (`mutants/registry.rs`). The native sites (`800..=899`) exist
/// only with the `sb-native` feature, and so do their entries. Ids `700..=799` (the comparator)
/// have no site yet; ids `500..=599` outside the three peephole tables are free.
pub(crate) const MUTANTS: &[(u32, &str)] = &[
    (0, "dp: the rot0 flag of an immediate operand is dropped"),
    (1, "dp: the rot0 flag is set on every immediate operand"),
    (2, "dp: the rotate of an immediate operand is dropped"),
    (3, "dp: the pc fold reads pc + 4 instead of pc + 8"),
    (4, "dp: the shift type of a register operand is dropped"),
    (5, "dp: Rm and Rs of a register-shifted operand are swapped"),
    (6, "dp: a sub with an immediate is emitted as an add"),
    (7, "dp: a cmp with a register is emitted as a tst"),
    (8, "dp: the S bit is ignored by the specialised ids"),
    (9, "dp: the pc fold accepts a shifted mov"),
    (10, "dp: the pc fold accepts adds"),
    (100, "mem: U flag inverted"),
    (101, "mem: P flag inverted"),
    (102, "mem: write-back ignores the post-index rule"),
    (103, "word/byte: byte and word kinds swapped"),
    (104, "word/byte: load and store kinds swapped"),
    (105, "word/byte: register-offset shift type dropped"),
    (
        106,
        "word/byte: register-offset shift amount from bits 11..8",
    ),
    (107, "word/byte: immediate offset cut to 8 bits"),
    (108, "half: immediate offset high nibble dropped"),
    (109, "half: ldrh and ldrsh swapped"),
    (110, "half: ldrsb and ldrsh swapped"),
    (111, "half: ldrd and strd swapped"),
    (112, "half: register-offset flag not set"),
    (113, "block: r0 dropped from the register list"),
    (114, "block: popcount off by one"),
    (115, "block: P and U swapped"),
    (116, "block: write-back dropped"),
    (117, "block: ldm and stm swapped"),
    (118, "literal: base is pc + 4"),
    (119, "literal: word rotate dropped"),
    (120, "literal: signed byte not extended"),
    (121, "literal: offset sign inverted"),
    (122, "literal: halfword read at the unaligned byte"),
    (123, "literal: LDR_ABS address off by 4"),
    (
        124,
        "word/byte: RRX register offset lowered instead of Generic",
    ),
    (200, "flow: guard polarity of a followed taken branch"),
    (201, "flow: guard polarity of a followed fall-through"),
    (202, "flow: bl link address off by one word"),
    (203, "flow: exit done off by one"),
    (204, "flow: exit last_pc is the next word"),
    (205, "flow: inlined return compares the wrong address"),
    (206, "flow: bx exit without interworking"),
    (207, "flow: mov pc exit with interworking"),
    (208, "flow: inlined return keeps the call depth"),
    (209, "flow: guard cap off by one"),
    (210, "trace: stale early exit target is the store itself"),
    (211, "trace: n_guest one short"),
    (212, "trace: no early exit on stores"),
    (213, "trace: words snapshot of an instruction is wrong"),
    (214, "trace: a flipped prediction is ignored"),
    (215, "trace: literal fold registers no word"),
    (216, "trace: a followed branch has no uop to count it"),
    (300, "xalu: adc ignores the carry in"),
    (301, "xalu: sbc inverts the carry in"),
    (302, "xalu: rsb operands are not swapped"),
    (303, "xalu: logic operations clear V"),
    (
        304,
        "xalu: an immediate with rotation 0 takes its carry from bit 31",
    ),
    (305, "xalu: a register shift amount is 5 bits wide"),
    (306, "xalu: lsr and asr #0 are no shift"),
    (307, "xalu: test operations write back"),
    (308, "xalu: the cmp special case inverts the carry"),
    (309, "xalu: flags are written without S"),
    (310, "xalu: rrx takes a zero carry in"),
    (311, "xalu: cmp_imm adds"),
    (312, "xalu: mvn_imm does not invert"),
    (313, "xalu: tst_reg clears C"),
    (314, "xalu: mla drops the accumulator"),
    (315, "xalu: muls does not write the flags"),
    (316, "xalu: mul swaps the acc and S inputs"),
    (317, "xalu: the mul id dispatch ignores the acc bit"),
    (350, "xmem: word load drops the unaligned rotate"),
    (351, "xmem: word store keeps the low address bits"),
    (352, "xmem: load writes rd before the base write-back"),
    (353, "xmem: offset direction inverted"),
    (354, "xmem: post-indexed access uses the updated address"),
    (355, "xmem: halfword access keeps address bit 0"),
    (356, "xmem: ldrsb zero-extends"),
    (357, "xmem: ldrsh zero-extends"),
    (358, "xmem: ldrd writes the base back after the pair"),
    (359, "xmem: stm writes back after the last store"),
    (360, "xmem: ldm writes back when the base is in the list"),
    (361, "xmem: decrement-before block starts one word low"),
    (362, "xmem: pc not published to the bus"),
    (363, "xmem: strd stores the high word first"),
    (364, "xmem: register offset ignores the shift type"),
    (365, "xmem: ldr_abs drops the unaligned rotate"),
    (366, "xmem: store write-back dropped"),
    (400, "pred: skips one uop too many"),
    (401, "pred: condition inverted"),
    (402, "guard: condition inverted"),
    (403, "guard_reg_eq: exits when equal"),
    (404, "loop_back: budget test ignores n_guest"),
    (405, "loop_back: iterations are not accumulated"),
    (406, "generic: no early exit after a store"),
    (407, "generic: the nibble is not reloaded"),
    (408, "generic_end: the nibble is not spilled"),
    (409, "mrs: reads the flags of the cpu, not the nibble"),
    (410, "mrs: the SPSR bit is ignored"),
    (411, "msr_c: writes the T bit"),
    (412, "msr_c: mode changes are not counted"),
    (413, "msr_c: the immediate form reads the register"),
    (414, "msr_c: writes the flag bits"),
    (415, "cmp_guard: condition inverted"),
    (416, "cmp_guard: the compare does not write the flags"),
    (417, "mov_pair: halves swapped"),
    (418, "ldr_pair: second load at the pc of the first"),
    (419, "ldr_pair: second load into the first destination"),
    (420, "tst_guard: keeps the old carry"),
    (421, "loop_back: ignores the watch request"),
    (450, "run_sb: no stale exit after a store"),
    (451, "finish: the loop accumulator is not counted"),
    (452, "finish: the flags are not written back"),
    (453, "finish: bus.pc is not set"),
    (454, "finish: an indirect exit does not interwork"),
    (455, "finish: the budget is not decremented"),
    (456, "finish: cpu.r[15] is not set"),
    (457, "finish: the exit counts one instruction too few"),
    (
        458,
        "run_sb: only STR_IMM and STM end the trace after a store",
    ),
    (500, "flagopt: a store does not make the flags live"),
    (501, "flagopt: a guard does not make the flags live"),
    (502, "flagopt: GENERIC does not make the flags live"),
    (503, "flagopt: the condition of a PRED is not a read"),
    (504, "flagopt: adc/sbc/rsc do not read C"),
    (505, "flagopt: the skip path of a PRED is ignored"),
    (506, "flagopt: an exit does not make the flags live"),
    (
        507,
        "flagopt: a logic S operation on a register overwrites C",
    ),
    (508, "flagopt: an unrotated immediate overwrites C"),
    (
        509,
        "flagopt: only N and Z are checked before dropping a definition",
    ),
    (510, "flagopt: rrx does not read C"),
    (511, "flagopt: MRS does not make the flags live"),
    (512, "flagopt: a dead compare becomes a move of r1"),
    (513, "flagopt: a dead compare loses its instruction count"),
    (514, "flagopt: the switch is ignored"),
    (515, "flagopt: the twin is the id minus two"),
    (525, "flagopt: GENERIC is taken not to write flags"),
    (530, "fuse: a pair inside a PRED body is fused"),
    (531, "fuse: the second uop of a fused pair is kept"),
    (532, "fuse: the exit of a fused guard is lost"),
    (533, "fuse: the switch is ignored"),
    (
        534,
        "fuse: the fused uop takes the pc of the second instruction",
    ),
    (535, "fuse: the fused uop counts one instruction"),
    (536, "fuse: the offsets of a load pair are swapped"),
    (537, "fuse: the destinations of a move pair are swapped"),
    (538, "fuse: the condition of a fused guard is inverted"),
    (
        539,
        "fuse: a fused guard is made of the compare two uops back",
    ),
    (560, "pred: members of different conditions are merged"),
    (561, "pred: a body that writes flags does not end the run"),
    (562, "pred: the merged skip count is one too long"),
    (563, "pred: runs longer than MAX_RUN are merged"),
    (564, "pred: members that are not adjacent are merged"),
    (565, "pred: a body with a control uop is merged"),
    (566, "pred: the switch is ignored"),
    (600, "run_fast: the budget test is skipped"),
    (601, "run_fast: the until/stop page test is skipped"),
    (602, "run_fast: no stale drain after a trace run"),
    (603, "run_fast: a dead link is followed"),
    (
        604,
        "run_fast: the pages of a built trace are not marked as code",
    ),
    (605, "run_fast: the fault of a trace run is dropped"),
    (606, "run_fast: a looked-up successor is not linked"),
    (640, "loopshape: a falling counter is moved up"),
    (
        641,
        "loopshape: the lap that reaches the limit is skipped too",
    ),
    (642, "loopshape: the skip ignores the budget room"),
    (643, "loopshape: the skipped laps are not counted"),
    (644, "loopshape: a rising counter may wrap"),
    (645, "loopshape: a body with an extra uop is accepted"),
    (
        646,
        "loopshape: an at-least exit is treated as an equality exit",
    ),
    (
        647,
        "loopwatch: a skip is taken without comparing the state",
    ),
    (648, "loopwatch: impurity does not end the window"),
    (649, "loopwatch: one period too many is skipped"),
    (650, "cache: revalidation accepts a changed word"),
    (
        651,
        "cache: a page that keeps traces is not flagged HOOK_C again",
    ),
    (652, "cache: a hooked page keeps its unchanged traces"),
    (653, "cache: the volatile rule fires one change early"),
    (654, "cache: a dropped trace keeps its dispatch count"),
    (655, "cache: a killed trace stays in the entry table"),
    (
        660,
        "run_fast: no stale drain after a tier-1 slice (DRV/CACHE block 660..=669)",
    ),
    (670, "fast long mul: always unsigned"),
    (671, "fast long mul: the accumulate bit is ignored"),
    (672, "fast long mul: N from the low word"),
    (
        673,
        "fast long mul: the high word is written before the low word",
    ),
    (674, "fast clz: counts trailing zeros"),
    (675, "fast ldm pc: the write-back is skipped"),
    (
        676,
        "fast ldm pc: written back although the base is in the list",
    ),
    (677, "fast ldm pc: the condition is ignored"),
    (678, "fast ldm pc: the pc load does not interwork"),
    (679, "fast ldm pc: decrement-before starts one word low"),
    (680, "fast ldm pc: the pc is the lowest word of the block"),
    (681, "fast bl: the link register is not written"),
    (682, "fast bl: the condition is ignored"),
    (
        683,
        "fast bl: a failed condition leaves the pc on the instruction",
    ),
    (684, "fast long mul: the condition is ignored"),
    #[cfg(feature = "sb-native")]
    (800, "native adc ignores the carry in"),
    #[cfg(feature = "sb-native")]
    (801, "native sbc inverts the carry in"),
    #[cfg(feature = "sb-native")]
    (802, "native rsb does not swap its operands"),
    #[cfg(feature = "sb-native")]
    (803, "native logic ops with S clear V"),
    #[cfg(feature = "sb-native")]
    (
        804,
        "native immediate with rotation 0 takes carry from bit 31",
    ),
    #[cfg(feature = "sb-native")]
    (805, "native register shift amount is 5 bits"),
    #[cfg(feature = "sb-native")]
    (806, "native lsr/asr #0 is no shift"),
    #[cfg(feature = "sb-native")]
    (807, "native test ops write the register"),
    #[cfg(feature = "sb-native")]
    (808, "native cmp inverts the carry"),
    #[cfg(feature = "sb-native")]
    (809, "native flags are written without S"),
    #[cfg(feature = "sb-native")]
    (810, "native rrx shifts in zero"),
    #[cfg(feature = "sb-native")]
    (811, "native cmp_imm adds"),
    #[cfg(feature = "sb-native")]
    (812, "native mvn_imm is not inverted"),
    #[cfg(feature = "sb-native")]
    (813, "native tst_reg clears C"),
    #[cfg(feature = "sb-native")]
    (814, "native subtract overflow sees b, not !b"),
    #[cfg(feature = "sb-native")]
    (815, "native lsl by 32 has carry 0"),
    #[cfg(feature = "sb-native")]
    (816, "native asr by 32 or more has carry 0"),
    #[cfg(feature = "sb-native")]
    (817, "native ror by a multiple of 32 keeps C"),
    #[cfg(feature = "sb-native")]
    (818, "native lsr by 32 does not clear the value"),
    #[cfg(feature = "sb-native")]
    (819, "native condition HI is c or !z"),
    #[cfg(feature = "sb-native")]
    (820, "native conditions GE and LT are swapped"),
    #[cfg(feature = "sb-native")]
    (821, "native sub and cmp add"),
    #[cfg(feature = "sb-native")]
    (822, "native sub_imm adds"),
    #[cfg(feature = "sb-native")]
    (823, "native orr_imm ands"),
    #[cfg(feature = "sb-native")]
    (824, "native add_reg adds rn twice"),
    #[cfg(feature = "sb-native")]
    (825, "native register shift amount is 9 bits"),
    #[cfg(feature = "sb-native")]
    (826, "native Z flag is inverted"),
    #[cfg(feature = "sb-native")]
    (827, "native adc carry out ignores the carry in"),
    #[cfg(feature = "sb-native")]
    (850, "native mem: a load ignores HOOK_R"),
    #[cfg(feature = "sb-native")]
    (851, "native mem: a store ignores HOOK_C and HOOK_W"),
    #[cfg(feature = "sb-native")]
    (852, "native mem: an unaligned word load is not rotated"),
    #[cfg(feature = "sb-native")]
    (853, "native mem: a word load uses the unaligned address"),
    #[cfg(feature = "sb-native")]
    (854, "native mem: a halfword access uses the odd address"),
    #[cfg(feature = "sb-native")]
    (855, "native mem: ldrsb zero-extends"),
    #[cfg(feature = "sb-native")]
    (856, "native mem: ldrsh zero-extends"),
    #[cfg(feature = "sb-native")]
    (857, "native mem: the write-back is skipped"),
    #[cfg(feature = "sb-native")]
    (858, "native mem: the U flag is inverted"),
    #[cfg(feature = "sb-native")]
    (
        859,
        "native mem: the P flag is ignored (always pre-indexed)",
    ),
    #[cfg(feature = "sb-native")]
    (
        860,
        "native mem: a load with rn == rd lets the write-back win",
    ),
    #[cfg(feature = "sb-native")]
    (861, "native mem: a store reads rd after the write-back"),
    #[cfg(feature = "sb-native")]
    (862, "native mem: ldrd swaps the halves"),
    #[cfg(feature = "sb-native")]
    (863, "native mem: ldrd/strd skip the page-end check"),
    #[cfg(feature = "sb-native")]
    (864, "native mem: ldm/stm skip the page-end check"),
    #[cfg(feature = "sb-native")]
    (
        865,
        "native mem: stm writes the base back before the first store",
    ),
    #[cfg(feature = "sb-native")]
    (
        866,
        "native mem: ldm writes the base back although it is in the list",
    ),
    #[cfg(feature = "sb-native")]
    (
        867,
        "native mem: ldm/stm decrement-before starts one word too low",
    ),
    #[cfg(feature = "sb-native")]
    (868, "native mem: a register offset ignores the shift type"),
    #[cfg(feature = "sb-native")]
    (
        869,
        "native mem: a register offset LSR #0 shifts by 0, not 32",
    ),
    #[cfg(feature = "sb-native")]
    (
        870,
        "native mem: a register offset ASR #0 shifts by 0, not 32",
    ),
    #[cfg(feature = "sb-native")]
    (871, "native mem: ldr_abs does not rotate"),
    #[cfg(feature = "sb-native")]
    (
        872,
        "native mem: the side exit reports the next instruction",
    ),
    #[cfg(feature = "sb-native")]
    (873, "native mem: the page-end check is off by one word"),
    #[cfg(feature = "sb-native")]
    (874, "native mem: strb stores a halfword"),
    #[cfg(feature = "sb-native")]
    (875, "native mem: strh stores a byte"),
    #[cfg(feature = "sb-native")]
    (877, "native mem: ldm loads descending"),
    #[cfg(feature = "sb-native")]
    (
        878,
        "native mem: a register offset is added whatever U says",
    ),
    #[cfg(feature = "sb-native")]
    (879, "native mem: a halfword register offset is shifted"),
    #[cfg(feature = "sb-native")]
    (
        880,
        "native flow: a guard takes its exit when the condition fails",
    ),
    #[cfg(feature = "sb-native")]
    (
        881,
        "native flow: guard_reg_eq leaves when the register is equal",
    ),
    #[cfg(feature = "sb-native")]
    (
        882,
        "native flow: a predicated body runs when the condition fails",
    ),
    #[cfg(feature = "sb-native")]
    (883, "native flow: HI is C or Z"),
    #[cfg(feature = "sb-native")]
    (884, "native flow: GE is N != V"),
    #[cfg(feature = "sb-native")]
    (
        885,
        "native flow: loop_back leaves for the interpreter instead of looping",
    ),
    #[cfg(feature = "sb-native")]
    (
        887,
        "native flow: the second half of a fused pair retires nothing before it",
    ),
    #[cfg(feature = "sb-native")]
    (888, "native flow: LS is not C and Z"),
    #[cfg(feature = "sb-native")]
    (889, "native flow: GT ignores Z"),
    #[cfg(feature = "sb-native")]
    (890, "native flow: LE is Z and N != V"),
    #[cfg(feature = "sb-native")]
    (891, "native flow: CS is not C"),
    #[cfg(feature = "sb-native")]
    (
        892,
        "native flow: guard_reg_eq compares the low halfword only",
    ),
    #[cfg(feature = "sb-native")]
    (893, "native flow: a predicated body is one uop short"),
    #[cfg(feature = "sb-native")]
    (894, "native mem: stm stores the highest register first"),
    #[cfg(feature = "sb-native")]
    (895, "native mem: strd stores the high word first"),
    #[cfg(feature = "sb-native")]
    (896, "native backend: bus.pc is not set after a static exit"),
    #[cfg(feature = "sb-native")]
    (
        897,
        "native backend: the fault of the stepped instruction is dropped",
    ),
    #[cfg(feature = "sb-native")]
    (898, "native backend: the loop limit is unbounded"),
    #[cfg(feature = "sb-native")]
    (899, "native backend: a run is not refused while probing"),
    (900, "mul: the Rd and Rn fields are swapped"),
    (901, "mul: the accumulate bit is ignored"),
    (902, "mul: the S bit is ignored"),
    (903, "mul: a long multiply is accepted"),
    (904, "mul: a pc operand is accepted"),
    (905, "mul: S is always set"),
    (906, "mul: the kinds acc and S are swapped"),
    (907, "mla: the accumulator register is dropped"),
];

#[cfg(test)]
mod tests {
    use super::MUTANTS;

    #[test]
    fn the_table_is_sorted_by_id() {
        assert!(MUTANTS.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
