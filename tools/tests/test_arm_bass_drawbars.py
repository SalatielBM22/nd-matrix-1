"""The level bookkeeping of the Bass drawbar probe (no firmware)."""

from __future__ import annotations

import arm_bass_drawbars as bd


def table(rule) -> bd.Table:
    return {(a, b): rule(a, b) for a in range(3) for b in range(3)}


def test_dependencies_name_the_drawbar_each_level_follows():
    levels = table(lambda a, b: [10 * a, 7 * b, 10 * a + 7 * b, 5])
    assert bd.dependencies(levels) == ["16'", "8'", "16'+8'", "-"]


def test_additive_error_is_zero_for_a_sum_and_not_for_a_product():
    assert bd.additive_error(table(lambda a, b: [10 * a + 7 * b + 3])) == [0]
    assert bd.additive_error(table(lambda a, b: [a * b, a + b])) == [4, 0]


def test_rows_name_the_positions_the_entries_and_the_words():
    assert bd.level_row((8, 4), [[1, 2], [3]]) == "16' 8 8' 4: [1, 2] / [3]"
    assert bd.entry_row(1, 0, [0x9524D]) == "item 1 entry 0: 1 words 0x9524d"
    assert bd.entry_row(0, 1, []) == "item 0 entry 1: 0 words"
    assert bd.edit_row(8, 0, [8, 0, 0], [0x95260]) == (
        "edit Db1=8 Db2=0: positions [8, 0, 0], 1 words differ from 8/8 0x95260"
    )


def test_the_edits_are_the_first_two_drawbar_ids():
    assert bd.EDITS == {"Db1": 0x16D, "Db2": 0x16E}
    assert len(bd.POSITION_WORDS) == 3
    assert list(bd.POSITIONS) == list(range(9))


def test_writing_ids_are_those_whose_values_leave_different_positions():
    positions = {0x16B: [[8, 8, 8], [8, 8, 8]], 0x16D: [[0, 8, 8], [3, 8, 8]]}
    assert bd.writing_ids(positions) == [0x16D]
    assert not set(bd.OTHER_IDS) & set(bd.EDITS.values())


def test_the_parser_defaults_to_a_low_key():
    a = bd.build_parser().parse_args(["code.bin", "sram.bin", "k.snap"])
    assert a.key == 36
