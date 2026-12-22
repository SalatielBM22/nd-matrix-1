"""Unit tests for tools/arm_morph_fraction.py (pure helpers, no firmware)."""

from __future__ import annotations

import arm_morph_fraction as mf
import pytest


def test_dispatched_uses_v_over_128_and_exact_one_at_127() -> None:
    assert mf.dispatched(10, 64, 64, 0, 127) == 42.0
    assert mf.dispatched(10, 64, 127, 0, 127) == 74.0
    assert mf.dispatched(100, 100, 127, 0, 127) == 127.0
    assert mf.dispatched(10, -100, 127, 0, 127) == 0.0


def test_pick_midi_hits_the_target_fractions_inside_the_range() -> None:
    picked = mf.pick_midi(10, 1, 0, 127)
    assert picked == [32, 64, 96]
    for midi, target in zip(picked, mf.TARGETS, strict=True):
        assert mf.dispatched(10, 1, midi, 0, 127) == 10 + target


def test_pick_midi_drops_whole_values_clamped_values_and_duplicates() -> None:
    assert mf.pick_midi(10, 128, 0, 127) == []  # every value is a whole step
    assert mf.pick_midi(127, 5, 0, 127) == []  # clamped at the top
    assert len(mf.pick_midi(10, 1, 0, 127, targets=(0.5, 0.5))) == 1


WHOLE = {9: {"a": 1, "b": 0}, 10: {"a": 2, "b": 0}, 11: {"a": 3, "b": 0}}


@pytest.mark.parametrize(
    ("morphed", "expected"),
    [
        ({"a": 2, "b": 0}, "floor"),
        ({"a": 3, "b": 0}, "ceil"),
        ({"a": 1, "b": 0}, "step-1"),
        ({"a": 99, "b": 0}, "continuous"),
    ],
)
def test_classify_matches_the_morphed_words_to_a_whole_step(morphed: dict, expected: str) -> None:
    assert mf.classify(morphed, WHOLE, 10) == expected


def test_classify_reports_ties_and_silence() -> None:
    same = {10: {"a": 1}, 11: {"a": 1}}
    assert mf.classify({}, {10: {}, 11: {}}, 10) == "no-words"
    assert mf.classify({"a": 1}, same, 10) == "no-change"
    tie = {9: {"a": 0}, 10: {"a": 1}, 11: {"a": 1}}
    assert mf.classify({"a": 1}, tie, 10) == "either"


def test_parse_case_splits_the_four_fields() -> None:
    case = "Program/Bank A/x.ns4p|fx0|Edt_Effects_kDlyMix|at"
    assert mf.parse_case(case) == ("Program/Bank A/x.ns4p", "fx0", "Edt_Effects_kDlyMix", "at")
    for bad in ("a|b|c", "a|b|c|knob"):
        with pytest.raises(ValueError):
            mf.parse_case(bad)


def test_rows_csv_has_the_header_and_quotes_commas() -> None:
    text = mf.rows_csv([("p, q", "fx0", "id", "at", 64, "1.5000", "floor", 2)])
    assert text.splitlines() == [
        ",".join(mf.FIELDS),
        '"p, q",fx0,id,at,64,1.5000,floor,2',
    ]
