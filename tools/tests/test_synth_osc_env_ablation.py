"""Tests for tools/synth_osc_env_ablation.py (synthetic rows, no firmware files)."""

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import synth_osc_env_ablation as ab  # noqa: E402

HEAD = "program,layer,t_ms,oracle_st,model_st,native_fw_st,native_lin_st\n"


def write(tmp_path: Path, body: str) -> Path:
    p = tmp_path / "t.csv"
    p.write_text(HEAD + body, encoding="utf-8")
    return p


def test_per_layer_errors_and_direction(tmp_path):
    p = write(
        tmp_path, "X,A,10,10.0,10.0,9.0,4.0\nX,A,20,10.0,10.0,11.0,6.0\nY,B,10,0.0,0.0,0.1,0.3\n"
    )
    layers = ab.per_layer(ab.load(p))
    xa = next(x for x in layers if x["program"] == "X")
    assert xa["n"] == 2
    assert abs(xa["err_on"] - 1.0) < 1e-9
    assert abs(xa["err_off"] - 5.0) < 1e-9
    assert xa["peak_oracle_st"] == 10.0


def test_audible_filter_drops_floor_layers(tmp_path):
    p = write(tmp_path, "X,A,10,10.0,10.0,9.0,4.0\nY,B,10,0.0,0.0,0.1,0.3\n")
    layers = ab.per_layer(ab.load(p))
    assert ab.aggregate(layers, False)["layers"] == 2
    a = ab.aggregate(layers, True)
    assert a["layers"] == 1 and a["closer"]


def test_main_prints_table(tmp_path, capsys):
    p = write(tmp_path, "X,A,10,10.0,10.0,9.0,4.0\n")
    assert ab.main([str(p)]) == 0
    assert "on closer: True" in capsys.readouterr().out


def test_exclude_drops_layer(tmp_path, capsys):
    p = write(tmp_path, "X,A,10,10.0,10.0,9.0,4.0\nY,B,10,3.0,3.0,3.0,0.0\n")
    assert ab.main([str(p), "--exclude", "X:A"]) == 0
    out = capsys.readouterr().out
    assert "X | A" not in out and "Y | B" in out


def test_exclude_without_colon_is_rejected(tmp_path):
    p = write(tmp_path, "X,A,10,10.0,10.0,9.0,4.0\n")
    with pytest.raises(SystemExit):
        ab.main([str(p), "--exclude", "X"])
