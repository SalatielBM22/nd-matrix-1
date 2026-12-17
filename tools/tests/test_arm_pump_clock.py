"""Unit tests for tools/arm_pump_clock.py (pure laws; the runs need local firmware)."""

from __future__ import annotations

import csv
from pathlib import Path

import arm_pump_clock as pc
import pytest

DATA = (
    Path(__file__).resolve().parents[2] / "docs" / "research" / "data" / "pump-clock-arm-words.csv"
)


def test_the_arm_word_law_matches_the_five_captured_tempos() -> None:
    rows = list(csv.DictReader(DATA.read_text(encoding="utf-8").splitlines()))
    assert len(rows) == 5
    for row in rows:
        assert pc.clock_increment(float(row["bpm"])) == int(row["arm_word_dm_0xB016E"], 16)


def test_a_bad_tempo_gives_no_word() -> None:
    assert pc.clock_increment(0.0) == 0
    assert pc.clock_increment(-3.0) == 0
    assert pc.clock_increment(float("nan")) == 0
    assert pc.clock_increment(float("inf")) == 0


def test_the_step_per_pass_is_the_floor_of_r1_over_256() -> None:
    # sharc-live (PNO core 1): 0, 0, 0, 1, 1, 1, 1, 2 at these words; 12,988 at 0x32BC1C.
    for r1, step in [
        (0x7F, 0),
        (0x80, 0),
        (0x81, 0),
        (0x17F, 1),
        (0x180, 1),
        (0x1FF, 1),
        (0x200, 2),
    ]:
        assert pc.step_per_pass(r1) == step
    assert pc.step_per_pass(0x32BC1C) == 12_988
    assert pc.step_per_pass(0x3051A1) == 12_369


@pytest.mark.parametrize("bpm", [30, 90, 120, 126, 200])
def test_one_wrap_is_32_beats_within_the_floor_error(bpm: int) -> None:
    assert pc.wrap_beats(bpm) == pytest.approx(32.0, rel=4.0e-4)
