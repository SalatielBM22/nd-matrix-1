"""Tests for `tools/wave_bank_ablation.py` (synthetic rows and arrays, no firmware, no ns4)."""

from __future__ import annotations

import struct
from pathlib import Path

import numpy as np
import wave_bank_ablation as wba


def test_tap_dir_name_drops_spaces_and_honours_the_alias() -> None:
    assert wba.tap_dir_name("Broken Chip") == "BrokenChip"
    assert wba.tap_dir_name("Dance Lead") == "dl"


def test_programs_lists_ten_with_the_seven_wavetable_ones_first() -> None:
    assert len(wba.PROGRAMS) == 10
    assert wba.PROGRAMS[0] == ("D", "Broken Chip")
    assert wba.PROGRAMS[6] == ("D", "70s CP Strings")


def test_metrics_is_none_for_silence_and_missing_shape() -> None:
    assert wba.metrics({"silent": True}) is None
    assert (
        wba.metrics({"silent": False, "treble_diff_db": 1.0, "shape": {"mean_abs_db": None}})
        is None
    )
    ok = {"silent": False, "treble_diff_db": -3.5, "shape": {"mean_abs_db": 7.25}}
    assert wba.metrics(ok) == (3.5, 7.25)


def test_summarize_skips_unchanged_and_silent_and_counts_direction() -> None:
    rows = [
        {"changed": True, "placeholder": (10.0, 20.0), "bank": (4.0, 10.0)},  # closer on both
        {"changed": True, "placeholder": (2.0, 10.0), "bank": (6.0, 14.0)},  # worse on both
        {"changed": False, "placeholder": (9.0, 9.0), "bank": (9.0, 9.0)},  # unchanged: skipped
        {"changed": True, "placeholder": None, "bank": (1.0, 1.0)},  # silent: skipped
        {"changed": True, "placeholder": (5.0, 5.0), "bank": (5.0, 5.0)},  # same score: skipped
    ]
    a = wba.summarize(rows)
    assert a["programs"] == 2
    assert a["shape_closer"] == 1 and a["treble_closer"] == 1
    assert a["shape_placeholder"] == 15.0 and a["shape_bank"] == 12.0
    assert a["treble_placeholder"] == 6.0 and a["treble_bank"] == 5.0


def test_summarize_of_nothing_is_zero() -> None:
    a = wba.summarize([])
    assert a["programs"] == 0 and a["shape_bank"] == 0.0


def test_digest_differs_for_different_files(tmp_path: Path) -> None:
    (tmp_path / "a").write_bytes(b"x")
    (tmp_path / "b").write_bytes(b"y")
    assert wba.digest(tmp_path / "a") != wba.digest(tmp_path / "b")
    assert len(wba.digest(tmp_path / "a")) == 16


def test_compare_runs_on_a_wav_and_a_pno2_tap(tmp_path: Path) -> None:
    rate = 48000
    t = np.arange(rate) / rate
    x = (0.4 * np.sin(2 * np.pi * 440 * t) + 0.2 * np.sin(2 * np.pi * 1320 * t)).astype("<f4")
    pcm = (np.clip(x, -1, 1) * 32767).astype("<i2")
    wav = tmp_path / "a.wav"
    data = pcm.tobytes()
    hdr = (
        b"RIFF"
        + struct.pack("<I", 36 + len(data))
        + b"WAVEfmt "
        + struct.pack("<IHHIIHH", 16, 1, 1, rate, rate * 2, 2, 16)
    )
    wav.write_bytes(hdr + b"data" + struct.pack("<I", len(data)) + data)
    ts = np.arange(86805) / 86804.6875
    lle = (0.4 * np.sin(2 * np.pi * 440 * ts) + 0.2 * np.sin(2 * np.pi * 1320 * ts)).astype("<f4")
    tap = tmp_path / "PNO2_tap.f32"
    tap.write_bytes(np.repeat(lle, 2).astype("<f4").tobytes()[: 32 * (len(lle) // 4)])
    res = wba.compare(wav, tap, "t")
    m = wba.metrics(res)
    assert m is not None and m[1] < 6.0


def test_main_rejects_an_unknown_program_name(tmp_path: Path) -> None:
    import pytest

    with pytest.raises(SystemExit):
        wba.main(
            ["--ns4", "x", "--tables", "x", "--programs", str(tmp_path), "--taps", str(tmp_path),
             "--work", str(tmp_path / "w"), "--only", "No Such Program"]
        )  # fmt: skip


def test_nearly_equal_scores_are_a_tie_and_leave_the_mean() -> None:
    rows = [
        {"changed": True, "placeholder": (63.50, 15.68), "bank": (63.53, 15.70)},
        {"changed": True, "placeholder": (10.0, 10.0), "bank": (4.0, 8.0)},
    ]
    assert wba.is_tie(rows[0]["placeholder"], rows[0]["bank"])
    assert not wba.is_tie(rows[1]["placeholder"], rows[1]["bank"])
    assert wba.summarize(rows)["programs"] == 1
