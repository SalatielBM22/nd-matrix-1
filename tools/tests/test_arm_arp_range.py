"""Span reading of `arm_arp_range` from recorded Down walks."""

from __future__ import annotations

import arm_arp_range as ar
import pytest


def test_the_top_is_the_first_note_plus_one() -> None:
    assert ar.span_of([83, 82, 81]) == (84, 25, 3)


def test_a_wrapped_walk_keeps_the_same_top() -> None:
    assert ar.span_of([61, 60, 71, 70]) == (71, 12, 4)


def test_a_walk_that_is_not_chromatic_is_refused() -> None:
    with pytest.raises(ValueError, match="chromatic"):
        ar.span_of([70, 68])
    with pytest.raises(ValueError, match="two notes"):
        ar.span_of([70])


def test_csv_is_sorted_by_raw() -> None:
    runs = [{"raw": 127, "notes": [106, 105]}, {"raw": 0, "notes": [70, 69]}]
    assert ar.csv_lines(runs) == [ar.CSV_HEADER, "0,71,12,2", "127,107,48,2"]


def test_predicted_pool_adds_whole_octaves_then_single_notes() -> None:
    assert ar.predicted_pool([64, 60, 67], 0) == [60, 64, 67]
    assert ar.predicted_pool([60, 64, 67], 24) == [60, 64, 67, 72, 76, 79]
    assert ar.predicted_pool([60], 16) == [60, 72]
    assert len(ar.predicted_pool([60], 127)) == 4


def test_a_morphed_value_is_q16_and_stays_in_range() -> None:
    assert ar.q16(7.5) == 7 * 65536 + 32768
    with pytest.raises(ValueError, match="0..127"):
        ar.q16(128)
