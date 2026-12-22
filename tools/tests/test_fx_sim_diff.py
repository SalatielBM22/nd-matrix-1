"""The effect-routine diff against the SHARC+ simulator (`docs/research/sharc-seq/fx_sim_*.py`,
`gen_census_probe.py --data-section`): the parts that need neither the simulator nor the images."""

import os
import sys

import pytest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "docs", "research", "sharc-seq"))
sys.path.insert(0, os.path.join(HERE, ".."))

import dag_probe as dag  # noqa: E402
import fx_sim_cases as cases  # noqa: E402
import fx_sim_compare as cmp  # noqa: E402
import fx_sim_diff as diff  # noqa: E402
import fx_sim_reloc as reloc  # noqa: E402
import gen_census_probe  # noqa: E402
import sim_batch  # noqa: E402
import simd_sysreg_probe as sysreg  # noqa: E402

NAMES = ["r0", "stky"]


def test_the_probe_slot_calls_the_routine_and_fills_the_delay_slots():
    assert diff.call_parcels(0x1206B0) == "06BE041206B0" + "00010001"
    assert diff.runs({5: 1, 6: 2, 9: 3}) == [(5, [1, 2]), (9, [3])]


def test_only_the_probe_artefact_bit_of_stky_is_ignored():
    sim = ["00000001 050A0000 AA"]
    assert cmp.compare(sim, ["00000001 054A0000 AA"], NAMES, 2, []) == []
    bad = cmp.compare(sim, ["00000001 854A0000 AA"], NAMES, 2, [])
    assert [w for w, _, _ in bad[0][1]] == ["stky"]
    # bit 22 of any other word is a real difference
    assert cmp.compare(["00400000 0 AA"], ["00000000 0 AA"], NAMES, 2, [])


def test_a_missing_or_faulted_line_is_a_difference():
    bad = cmp.compare([""], ["00000001 050A0000"], NAMES, 2, [])
    assert bad == [(0, [("line", "", "00000001 050A0000")])]


def test_flag_words_do_not_count_as_data_differences():
    bad = [
        (0, [("astat", "1", "2"), ("stky", "1", "2")]),
        (1, [("astaty", "1", "2"), ("r3", "3F800000", "3F800001")]),
    ]
    assert cmp.beyond_flags(bad) == [(1, [("r3", "3F800000", "3F800001")])]
    assert cmp.ulps([("astat", "00000000", "7F000000")]) == (0.0, 0.0)
    absolute, relative = cmp.ulps([("r3", "3F800000", "3F800001")])
    assert 0 < relative < 2e-7 and 0 < absolute < 2e-7


def test_moved_operands_move_their_pair_word_and_tables_move_whole():
    assert reloc.relocation([0xC03D4, 0xB000], [0xC0451, 0xB000]) == {
        0xC03D4: 0xC0451,
        0xC03D5: 0xC0452,
    }
    with pytest.raises(ValueError):
        reloc.relocation([1], [1, 2])
    with pytest.raises(ValueError):
        reloc.relocation([10, 10], [20, 30])
    tables = reloc.table_relocation([0xC0BD4], [0xE0A67], span=3)
    assert tables == {0xC0BD4: 0xE0A67, 0xC0BD5: 0xE0A68, 0xC0BD6: 0xE0A69}
    assert reloc.relocate([({}, {0xC0BD5: 7, 4: 1}, {0xC0BD4})], tables) == [
        ({}, {0xE0A68: 7, 4: 1}, {0xE0A67})
    ]


def test_words_under_the_probe_code_move_with_their_pointers():
    regs = {"i": [0xE05FB], "b": [0xE0600], "r": [0xE05FB]}
    moved_regs, words, written = cases.move_off_probe(
        regs, {0xE05FB: 0xE0601, 0xB000: 5}, {0xE05FB}
    )
    assert moved_regs == {"i": [0xE39FB], "b": [0xE3A00], "r": [0xE05FB]}
    assert words == {0xE39FB: 0xE3A01, 0xB000: 5}
    assert written == {0xE39FB}
    # the reverb's L2 and block 3 delay lines go to block 1, its block 3 words up
    _, words, _ = cases.move_off_probe(
        {"i": [], "b": []}, {0x8020104: 0xE0000}, set(), cases.REVERB_MOVES
    )
    assert words == {0xB2104: 0xE1000}


def test_every_routine_has_a_length_and_three_copies_but_the_single_image_ones():
    for name, (_, copies) in diff.ROUTINES.items():
        assert name in diff.LENGTH
        assert len(copies) == (1 if name in ("leslie", "spring") else 3)


def test_case_files_are_read_back_by_the_simulator_runner(tmp_path):
    path = tmp_path / "c.txt"
    head = "plus\nscr 00000001\ncode 1206b0 06BE0001\nwatch b000 2\n"
    path.write_text(head + "0001 0000000A | b000 0000000B 0000000C\n")
    scr, setup, got = sim_batch.read_cases(str(path))
    assert scr == [1]
    assert setup == {"code": [(0x1206B0, "06BE0001")], "dm": [], "watch": [(0xB000, 2)]}
    assert got == [("0001", [10], [(0xB000, [11, 12])])]


def test_the_probe_tables_can_be_placed_in_another_block(tmp_path):
    default, moved = tmp_path / "a", tmp_path / "b"
    gen_census_probe.main(str(default), True)
    gen_census_probe.main(str(moved), True, "seg_l1_block1")
    a, b = (default / "cens.asm").read_text(), (moved / "cens.asm").read_text()
    assert ".section/dm seg_dmda;" in a and "_pad" not in a
    assert ".section/dm seg_l1_block1;" in b and ".var _pad[0x6B00];" in b


def test_the_spring_scenario_keeps_its_buffers_below_the_dropped_addresses():
    mem, written = cases.spring_scenario(__import__("random").Random(1), 0)
    assert written and max(set(mem) | written) < 0xB8000
    assert cases.spring_registers({"m9": 0})["i1"] == 0xB0CAE


def test_tap_words_lose_the_flag_that_cancels_over_a_pair():
    assert cases.tap_without_flag(0xC0000C56) == 0xC56
    assert cases.tap_without_flag(0x3FFFF470) == 0xFFFFF470
    assert cases.tap_without_flag(0x40000258) == 0x258
    for untouched in (0x106, 0xFFFFFFC0, 0x3E95F619):
        assert cases.tap_without_flag(untouched) == untouched


def test_dag_probe_rules_differ_only_where_the_signed_bounds_matter():
    low = (0xB4800, 0x10, 0x5000, 0xB2000)
    assert {dag.rule(k, *low) for k in dag.RULES} == {0xB4810}
    below_zero = (0xB4800, 0xC0000C56, 0x5000, 0xB2000)
    assert dag.rule("signed", *below_zero) == 0xC00BA456
    assert dag.rule("unsigned", *below_zero) == 0xC00B5456
    assert len(dag.cases()) == 400 and {c[0] for c in dag.cases()} == {"post", "modify"}


def test_the_pno_reverb_reads_the_tap_words_at_its_own_base():
    memory = {0x9437A: 1, 0x943AF: 2, 0xB4800: 3}
    assert cases.with_pno_taps(memory) == {**memory, 0x95000: 1, 0x95035: 2}


def test_sysreg_probe_splits_a_listing_into_forms_and_ignores_pcem():
    dump = "00000000   0f7012345678   ustat1=0x12345678;\n00000001   773e00800000   r1=ustat1;\n"
    words = sysreg.parse_dump(dump)
    assert words == ["0f7012345678", "773e00800000"]
    assert sysreg.split_forms(["a; b;"], words) == ["0F7012345678773E0080000000010001" + "00010001"]
    assert sysreg.differing(["r0", "stky"], "1 00000000", "1 00400000") == []
    assert sysreg.differing(["r0"], "1", "2") == ["r0 sim 00000001 model 00000002"]
