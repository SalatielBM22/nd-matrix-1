"""Tests for `tools/lle_layer_probe.py` (synthetic logs and files, no firmware)."""

from __future__ import annotations

from pathlib import Path

import lle_layer_probe as llp
import pytest

LOG = """\
  pno2    3412.3 ms  short   0  in 0.000000/0.000000/-/nf0  out 0.243210/0.076726/1358/nf0
  fx1     683.0 ms  short   8  in 0.243210/0.054244/1360/nf0  out {fx1}/0.011470/1360/nf0
host: 10852 frames, nonzero 8132, peak {fx1}, rms 0.011470 (DSP frame rate 43402.34375 Hz)
"""


def test_layer_gain_quantises_the_level_to_seven_bits_then_squares() -> None:
    assert llp.layer_gain(1.0) == 1.0
    assert llp.layer_gain(0.0) == 0.0
    # 0.52755904 * 127 = 67.0 -> (67 / 127)^2
    assert llp.layer_gain(0.52755904) == pytest.approx((67 / 127) ** 2)
    # 0.2 * 127 = 25.4 -> 25
    assert llp.layer_gain(0.2) == pytest.approx((25 / 127) ** 2)


def test_parse_levels_reads_stage_and_host_lines() -> None:
    lv = llp.parse_levels(LOG.format(fx1="0.036789"))
    assert lv["pno2"]["out_peak"] == 0.243210
    assert lv["fx1"]["in_peak"] == 0.243210
    assert lv["fx1"]["out_peak"] == 0.036789
    assert lv["host"] == {"peak": 0.036789, "rms": 0.011470}


def test_gain_check_compares_the_fx1_ratio_with_the_law() -> None:
    full = LOG.format(fx1="0.036789")
    lower = LOG.format(fx1=f"{0.036789 * llp.layer_gain(0.52755904):.6f}")
    r = llp.gain_check(lower, full, 0.52755904, 1.0)
    assert r["measured"] == pytest.approx(r["law"], rel=1e-4)
    assert r["tap_a"] == r["tap_b"], "the gain is applied behind the tone chip"


def test_edit_variant_changes_a_copy_and_addresses_the_raw_table() -> None:
    base = {"synth": {"layer_a": {"level": 0.5, "raw": {"cutoff_idx": 16}}}}
    out = llp.edit_variant(base, {"level": 1.0, "raw.cutoff_idx": 100})
    assert out["synth"]["layer_a"] == {"level": 1.0, "raw": {"cutoff_idx": 100}}
    assert base["synth"]["layer_a"]["level"] == 0.5, "the input is not modified"


def test_diff_dirs_counts_changed_and_missing_lines(tmp_path: Path) -> None:
    a, b = tmp_path / "a", tmp_path / "b"
    a.mkdir()
    b.mkdir()
    (a / "pno2.msgs").write_text("--msg 0:0x1=0x2\n--msg 0:0x3=0x4\n")
    (b / "pno2.msgs").write_text("--msg 0:0x1=0x2\n--msg 0:0x3=0x9\n--msg 0:0x5=0x6\n")
    (a / "same.msgs").write_text("--msg 0:0x1=0x1\n")
    (b / "same.msgs").write_text("--msg 0:0x1=0x1\n")
    (b / "only_b.msgs").write_text("--msg 0:0x1=0x1\n")
    assert llp.diff_dirs(a, b) == {"only_b.msgs": 1, "pno2.msgs": 2, "same.msgs": 0}


def test_every_variant_edit_names_a_layer_a_field() -> None:
    assert {"lv100", "cut35", "cut2500", "env0", "fltoff"} <= set(llp.VARIANTS)
    assert llp.VARIANTS["cut2500"]["raw.cutoff_idx"] == 100


def test_diff_dirs_refuses_a_truncated_dump(tmp_path: Path) -> None:
    a, b = tmp_path / "a", tmp_path / "b"
    a.mkdir()
    b.mkdir()
    (b / llp.TRUNCATED_MARK).write_text("5 unowned writes were not kept\n")
    with pytest.raises(ValueError, match="truncated"):
        llp.diff_dirs(a, b)


def test_diff_dirs_refuses_a_capped_routed_log(tmp_path: Path) -> None:
    a, b = tmp_path / "a", tmp_path / "b"
    a.mkdir()
    b.mkdir()
    (a / "msgs-TRUNCATED.txt").write_text("7 routed messages were not logged\n")
    with pytest.raises(ValueError, match="truncated"):
        llp.diff_dirs(a, b)


def test_diff_dirs_rejects_operands_that_are_not_directories(tmp_path: Path) -> None:
    good = tmp_path / "good"
    good.mkdir()
    with pytest.raises(NotADirectoryError):
        llp.diff_dirs(tmp_path / "missing_a", tmp_path / "missing_b")
    with pytest.raises(NotADirectoryError):
        llp.diff_dirs(good, tmp_path / "missing")
    afile = tmp_path / "f.txt"
    afile.write_text("x")
    with pytest.raises(NotADirectoryError):
        llp.diff_dirs(afile, good)
