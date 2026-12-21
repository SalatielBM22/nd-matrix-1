"""Tests of tools/organ_level_collect.py."""

import json

import organ_level_collect as c
import pytest


def _row(entry, note, vel, lane, nofx, delta):
    return {
        "entry": entry,
        "engine": "Farfisa",
        "note": note,
        "velocity": vel,
        "lane": lane,
        "chain_nofx": nofx,
        "chain_nofx_swell_minus_dac": delta,
    }


ROWS = [
    _row("a", 60, 64, -20.0, -10.0, 8.0),
    _row("a", 60, 100, -20.0, -10.0, 8.0),
    _row("a", 48, 100, -22.0, -11.0, 10.0),
    _row("b", 60, 100, None, -12.0, None),
]


def _write(tmp_path, rows):
    p = tmp_path / "r.jsonl"
    p.write_text("\n".join(json.dumps(r) for r in rows) + "\n{}\nnot json\n", encoding="utf-8")
    return p


def test_summary_skips_silent_rows_and_lists_them(tmp_path):
    s = c.collect([_write(tmp_path, ROWS)])["summary"]
    assert (s["n"], s["min"], s["max"]) == (3, 8.0, 10.0)
    assert s["mean"] == pytest.approx(26.0 / 3)
    assert s["silent"] == ["b"]


def test_census_stdout_with_its_multiline_summary_is_collected(tmp_path):
    out = json.dumps(ROWS[0]) + "\n" + json.dumps(ROWS[3]) + "\n"
    out += '{\n  "by_engine": {\n    "Farfisa": {\n      "programs": 1\n    }\n  }\n}\n'
    p = tmp_path / "census_stdout.txt"
    p.write_text(out, encoding="utf-8")
    rows = c.read_rows([p])
    assert [r["entry"] for r in rows] == ["a", "b"]
    assert c.collect([p])["summary"]["n"] == 1


def test_silence_follows_the_lane_not_the_selected_column(tmp_path):
    rows = [_row("a", 60, 100, -20.0, -10.0, 8.0), _row("b", 60, 100, None, -12.0, None)]
    s = c.collect([_write(tmp_path, rows)], column="proc_nofx_swell_minus_dac")["summary"]
    assert s["silent"] == ["b"]  # `a` sounds on the lane, it only lacks the optional column
    assert s["n"] == 0
    assert s["missing_column"] == ["a"] and s["missing_column_rows"] == 1


def test_a_truncated_row_raises_instead_of_vanishing(tmp_path):
    p = tmp_path / "t.jsonl"
    p.write_text(json.dumps(ROWS[0]) + '\n{"entry": "b", "note": 6\n', encoding="utf-8")
    with pytest.raises(json.JSONDecodeError):
        c.read_rows([p])


def test_repeated_samples_at_one_velocity_are_not_a_velocity_spread():
    rows = [
        _row("a", 60, 64, -20.0, -10.0, 8.0),
        _row("a", 60, 64, -21.0, -10.0, 8.0),
        _row("a", 60, 100, -20.5, -10.0, 8.0),
    ]
    v = c.velocity_spread(rows)
    assert v["pairs"] == 1 and v["lane"] == pytest.approx(0.0)  # mean(-20, -21) = -20.5


def test_a_silent_lane_row_with_a_native_only_delta_stays_out_of_the_statistics(tmp_path):
    rows = [_row("a", 60, 100, -20.0, -10.0, 8.0), _row("b", 60, 100, None, -12.0, 5.0)]
    s = c.collect([_write(tmp_path, rows)])["summary"]
    assert (s["n"], s["mean"], s["silent"]) == (1, 8.0, ["b"])


def test_velocity_spread_is_the_largest_difference_between_velocities_of_one_note(tmp_path):
    rows = [*ROWS, _row("a", 60, 127, -19.0, -10.5, 8.0)]
    v = c.velocity_spread(c.read_rows([_write(tmp_path, rows)]))
    assert v["pairs"] == 1
    assert v["lane"] == pytest.approx(1.0) and v["chain_nofx"] == pytest.approx(0.5)


def test_collect_keeps_only_the_reported_columns_and_main_writes_the_file(tmp_path, capsys):
    src = _write(tmp_path, [{**ROWS[0], "tone": 1.0, "extra": 2}])
    out = tmp_path / "o.json"
    assert c.main([str(out), str(src)]) == 0
    doc = json.loads(out.read_text())
    assert "tone" not in doc["rows"][0] and doc["rows"][0]["lane"] == -20.0
    assert c.main([]) == 2
    assert capsys.readouterr().out


def test_an_empty_input_has_n_zero(tmp_path):
    assert c.collect([_write(tmp_path, [])])["summary"]["n"] == 0
