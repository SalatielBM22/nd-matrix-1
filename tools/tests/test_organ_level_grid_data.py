"""The grid data files back the numbers of docs/research/organ-level-lle-grid.md."""

import json
from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "docs" / "research" / "data"


def _load(name):
    return json.loads((DATA / name).read_text(encoding="utf-8"))


def test_vox_grid_is_42_rows_within_0_11_db_and_velocity_independent():
    d = _load("organ-level-vox-grid.json")
    s = d["summary"]
    assert (s["n"], len(d["rows"])) == (42, 42)
    assert -0.05 <= s["min"] and s["max"] <= 0.11
    assert s["velocity_spread_db"]["lane"] == 0.0 and s["velocity_spread_db"]["pairs"] == 21
    assert {r["engine"] for r in d["rows"]} == {"Vox"}
    assert {r["note"] for r in d["rows"]} == {48, 60, 72}


def test_farfisa_grid_has_ten_sounding_programs_and_one_silent_factory_program():
    d = _load("organ-level-farfisa-grid.json")
    s = d["summary"]
    sounding = {r["entry"] for r in d["rows"] if r["lane"] is not None}
    assert len(sounding) == 10 and s["silent"] == ["Program/Bank B/Fan Club Piano.ns4p"]
    assert s["n"] == 44 and s["min"] < 1.0 and s["max"] > 30.0
    assert s["velocity_spread_db"]["lane"] == 0.0


def test_pipe_grid_has_four_sounding_programs_of_thirteen():
    d = _load("organ-level-pipe-grid.json")
    assert len(d["rows"]) == 13 and d["summary"]["n"] == 4
    assert {r["engine"] for r in d["rows"]} == {"Pipe1", "Pipe2"}


def test_percussion_reader_file_lists_six_reading_pcs_with_equal_counts():
    d = _load("organ-percussion-reader.json")
    assert len(d["readers_pc_hex"]) == 6 and d["reads_identical_percussion_on_and_off"]
    assert abs(d["reads_per_pc"]["12221e"] * 2 - d["reads_per_pc"]["12216b"]) <= 2
    assert abs(d["lane_pno1_on_minus_off"]["rms_ratio_db"]) < 0.01


def test_the_pipe_legacy_bus_offset_is_arithmetic():
    import math

    unit = 127 * 1008 * 2**-23
    assert abs(20 * math.log10(0.08 / unit) - 14.39) < 0.005
