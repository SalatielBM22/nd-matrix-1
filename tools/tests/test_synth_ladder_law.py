"""Tests for the Ladder24 cutoff law table (no firmware needed, reads the committed CSVs)."""

from __future__ import annotations

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import synth_ladder_law as law  # noqa: E402


def test_position_is_the_ramp_and_clips_at_zero() -> None:
    assert math.isclose(law.position(52), 0.36083)
    assert math.isclose(law.position(81), 0.36083 + 29 * 0.0079301)
    assert law.position(0) == 0.0


def test_pole_follows_the_panel_law_within_the_useful_range() -> None:
    rows = {int(r[0]): r for r in law.table()}
    assert 0.97 < rows[52][5] < 0.98
    assert 0.995 < rows[80][5] < 1.005
    assert 1.03 < rows[100][5] < 1.04
    # corner of four equal one-pole sections: about 0.42 .. 0.49 of the pole frequency
    for knob in (52, 80, 100):
        assert 0.40 < rows[knob][6] / rows[knob][5] / 1.0 < 0.50


def test_committed_csv_matches_the_generator() -> None:
    assert law.main(["--check"]) == 0


def test_corner_is_below_the_pole_and_monotone_in_the_knob() -> None:
    t = law.table()
    corners = [r[4] for r in t]
    assert all(b > a for a, b in zip(corners, corners[1:]))
    assert all(r[4] < r[3] for r in t)
