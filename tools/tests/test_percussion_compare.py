import json

import numpy as np
import percussion_compare as p
import pytest
from test_compare_core_lle import wavf

R = p.COMMON_RATE


def tone(secs: float, perc_db: float | None, f0: float = 130.8128) -> np.ndarray:
    """8' line, a steady 4' drawbar at -30 dB and, when `perc_db` is set, a decaying 4' line
    (50 ms time constant) on top."""
    t = np.arange(int(R * secs)) / R
    x = 0.2 * np.sin(2 * np.pi * 2 * f0 * t) + 0.2 * 10 ** (-30 / 20) * np.sin(
        2 * np.pi * 4 * f0 * t
    )
    if perc_db is not None:
        amp = 0.2 * 10 ** (perc_db / 20)
        x = x + amp * np.exp(-t / 0.05) * np.sin(2 * np.pi * 4 * f0 * t)
    return x * np.clip(t / 0.005, 0.0, 1.0)


def test_a_decaying_partial_shows_most_in_the_first_window_and_only_on_its_line():
    on, off = tone(0.4, 0.0), tone(0.4, None)
    rows = p.on_minus_off(on, off, R)
    lines = p.lines_on_minus_off(on, off, R, 130.8128)
    assert len(rows) == len(p.WINDOWS)
    assert lines[0]["4"] > lines[1]["4"] > lines[2]["4"]
    assert lines[0]["4"] > 6.0
    assert all(abs(row["2"]) < 0.5 for row in lines)  # the 8' line is untouched


def test_identical_renders_differ_by_zero():
    x = tone(0.4, None)
    assert all(abs(v) < 1e-6 for r in p.on_minus_off(x, x, R) for v in r["bands"].values())


def test_silence_and_short_files_are_errors():
    with pytest.raises(ValueError, match="silent"):
        p.on_minus_off(tone(0.4, 0.0), np.zeros(R // 2), R)
    with pytest.raises(ValueError, match="shorter"):
        p.on_minus_off(tone(0.1, 0.0), tone(0.1, None), R)


def test_cli_writes_a_report_for_both_engines(tmp_path, capsys):
    files = {}
    for name, perc in (("on", 0.0), ("off", None)):
        f = tmp_path / f"{name}.wav"
        f.write_bytes(wavf(tone(0.4, perc), R))
        files[name] = f
    out = tmp_path / "r.json"
    args = [
        "--core",
        str(files["on"]),
        str(files["off"]),
        "--lle",
        str(files["on"]),
        str(files["off"]),
        "--lle-rate",
        str(R),
        "--f0",
        "130.8128",
        "--json",
        str(out),
    ]
    assert p.main(args) == 0
    assert "percussion on minus off" in capsys.readouterr().out
    rep = json.loads(out.read_text())
    assert set(rep) == {"core", "lle"} and rep["core"][0]["lines"]["4"] > 6.0


def test_cli_needs_an_engine():
    with pytest.raises(SystemExit):
        p.main(["--f0", "130.8"])
