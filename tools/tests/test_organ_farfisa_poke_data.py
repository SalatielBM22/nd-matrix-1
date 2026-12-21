"""Pins the committed poke grid and organ-only Pipe rows (D396)."""

import json
from pathlib import Path

import organ_farfisa_poke as p

DATA = Path(__file__).resolve().parents[2] / "docs" / "research" / "data"
POKES = json.loads((DATA / "organ-farfisa-word-pokes.json").read_text())
PIPE = json.loads((DATA / "organ-level-pipe-organ-only.json").read_text())["rows"]
GRID = json.loads((DATA / "organ-level-farfisa-grid.json").read_text())["rows"]


def test_the_grid_has_seven_sets_of_ten_programs_and_three_notes():
    rows = POKES["rows"]
    assert len(rows) == 7 * 10 * 3
    assert {r["set"] for r in rows} == set(p.SETS)
    assert {r["note"] for r in rows} == set(p.NOTES)
    assert all(r["host_dac"] is not None for r in rows)


def test_the_summary_is_what_the_report_function_computes_from_the_rows():
    rows = POKES["rows"]
    again = p.report(rows, p.native_by_cell(GRID))
    for s, want in POKES["summary"].items():
        for k, v in want.items():
            assert again[s][k] == v or abs(again[s][k] - v) < 1e-9, (s, k)


def test_unpoked_deltas_span_the_grid_range_of_d376():
    e0 = POKES["summary"]["E0"]
    assert 0.3 < e0["delta_min"] < 0.4
    assert 33.0 < e0["delta_max"] < 33.1
    assert e0["n"] == 30


def test_all_21_words_make_every_variant_lane_equal_to_the_all_stops_lane():
    s = POKES["summary"]
    assert s["ALL"]["family_dev_max"] < 0.001
    assert 28.0 < s["E0"]["family_dev_max"] < 28.2
    assert s["REST"]["family_dev_max"] < 2.2


def test_the_three_ranges_carry_most_and_the_block_alone_does_not():
    s = POKES["summary"]
    assert s["BLK"]["share_of_all_mean"] < 0.0
    assert s["REST"]["family_dev_max"] > 0.0  # the block contributes in combination
    assert 0.40 < s["TAB"]["share_of_all_mean"] < 0.50
    assert 0.85 < s["REST"]["share_of_all_mean"] < 0.90
    assert s["ALL"]["share_of_all_mean"] == 1.0


def test_the_all_stops_control_does_not_move_under_any_set():
    by = {(r["set"], r["prog"], r["note"]): r["host_dac"] for r in POKES["rows"]}
    for (s, prog, note), v in by.items():
        if prog == "FarfisaII_db888888888":
            assert v == by[("E0", prog, note)], s


def test_pipe_organ_only_rows_sit_between_minus_5_3_and_minus_3_4_dB():
    assert len(PIPE) == 12
    for r in PIPE:
        d = r["chain_nofx_swell_minus_dac"]
        assert -5.3 <= d <= -3.4, r["entry"]
        if r["entry"] != "CathedralPipes.ns4p":
            assert -5.3 <= d <= -4.99


def test_pipe_all_layers_values_are_kept_for_note_60_only():
    old = {r["entry"]: r["all_layers_chain_nofx_swell_minus_dac"] for r in PIPE if r["note"] == 60}
    assert [round(old[k], 1) for k in sorted(old)] == [20.3, 6.7, 16.7, 18.4]
    assert all(r["all_layers_chain_nofx"] is None for r in PIPE if r["note"] != 60)
