"""Unit tests for tools/piano_oq20_velocities.py."""

from __future__ import annotations

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import piano_oq20_velocities as mod


def test_note_times_s_matches_golden_fraction() -> None:
    on, off = mod.note_times_s(6000)
    assert math.isclose(on, 6000 / 8 / 24000.0)
    assert math.isclose(off, 6000 * 5 / 8 / 24000.0)


def test_linear_slope_db_per_vel_exact_line() -> None:
    vels = [32, 64, 100, 127]
    levels = [-30.0 + 0.12 * v for v in vels]
    slope = mod.linear_slope_db_per_vel(vels, levels)
    assert slope is not None
    assert math.isclose(slope, 0.12, rel_tol=1e-9, abs_tol=1e-9)


def test_linear_slope_db_per_vel_handles_degenerate_input() -> None:
    assert mod.linear_slope_db_per_vel([64], [-20.0]) is None
    assert mod.linear_slope_db_per_vel([64, 64], [-20.0, -18.0]) is None
    assert mod.linear_slope_db_per_vel([32, 64], [-20.0]) is None


def test_commands_include_velocity_and_flags() -> None:
    g = mod.golden_cmd(Path("bin"), Path("world"), 6000, 32, Path("wav"), Path("pins.txt"))
    assert "--scenario" in g and "smp-key" in g
    assert "--velocity" in g and "32" in g
    n = mod.native_cmd(Path("bin"), Path("bk.ns4b"), Path("out.wav"), 127, ["--piano-slew-fw"])
    assert "--velocity" in n and "127" in n
    assert "--piano-slew-fw" in n
    assert "--wav" in n and "out.wav" in n
    assert "--hold" in n and "6000" in n
