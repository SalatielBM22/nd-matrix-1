"""Unit tests for tools/fx_rvb_type6_words.py."""

import fx_rvb_type6_words as t6
import pytest


def test_differing_words_replace_type_7_and_row_words_move_to_the_ref_row():
    seven = {0x94384: 5, 0xC1B19: 0x3051A}
    p6 = {0x94384: 5, 0xC1A79: 0x1828D}
    p7 = {0x94384: 5, 0xC1A79: 0x3051A}
    assert t6.derive(seven, p6, p7) == {0x94384: 5, 0xC1B19: 0x1828D}


def test_a_differing_tap_block_is_refused():
    with pytest.raises(ValueError):
        t6.derive({0x94384: 1}, {0x94384: 1}, {0x94384: 2})


def test_a_word_type_7_does_not_write_is_refused():
    with pytest.raises(ValueError):
        t6.derive({}, {0xC1A79: 1}, {0xC1A79: 2})


def test_committed_file_is_current_and_has_the_64_words_of_a_type():
    assert t6.OUT.read_text(encoding="utf-8") == t6.render(t6.build())
    assert len(t6.build()) == 64


def test_type_6_differs_from_type_7_in_five_words_only():
    seven = t6.type_rows(t6.DATA / "fx-type-words.csv", 7)
    six = t6.build()
    assert sorted(hex(a) for a in six if six[a] != seven[a]) == [
        "0xc1b19",
        "0xc1b1c",
        "0xc1b29",
        "0xc1b2a",
        "0xc1b2c",
    ]
