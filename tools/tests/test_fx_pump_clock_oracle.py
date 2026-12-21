"""Unit tests for tools/fx_pump_clock_oracle.py (pure laws; the runs need the local FX image)."""

from __future__ import annotations

import csv
from pathlib import Path

import fx_pump_clock_oracle as po
import numpy as np

DATA = (
    Path(__file__).resolve().parents[2] / "docs" / "research" / "data" / "pump-clock-arm-words.csv"
)


def test_the_arm_word_matches_the_five_captured_tempos() -> None:
    rows = list(csv.DictReader(DATA.read_text(encoding="utf-8").splitlines()))
    assert len(rows) == 5
    for row in rows:
        assert po.arm_word(float(row["bpm"])) == int(row["arm_word_dm_0xB016E"], 16)


def test_the_script_writes_the_clock_word_before_every_pass_at_two_steps_per_pass() -> None:
    text = po.clock_script([(0x10, 7)], 126.0, 3)
    lines = text.splitlines()
    step = 2 * (po.arm_word(126.0) >> 8)
    assert lines[0] == "0 0x10 0x00000007"
    assert lines[1] == f"0 0x{po.POINTER:X} 0x{po.CLOCK_ADDRESS:X}"
    words = [int(ln.split()[2], 16) for ln in lines[2:]]
    assert words == [0, step, 2 * step]
    assert [int(ln.split()[0]) for ln in lines[2:]] == [0, 1, 2]


def test_the_duck_rate_finds_the_envelope_frequency() -> None:
    rate = po.FRAME_RATE
    t = np.arange(int(6 * rate)) / rate
    gain = 0.6 + 0.4 * np.cos(2 * np.pi * 2.1 * t)
    y = np.stack([gain * np.sin(2 * np.pi * 440 * t)] * 2, axis=1)
    assert abs(po.duck_rate(y, rate) - 2.1) < 0.01
