import drawbar_sweep_compare as s
import numpy as np
import pytest

R = 48000


def line(hz: float, amp: float, on: float = 0.05, secs: float = 0.5) -> np.ndarray:
    t = np.arange(int(R * secs)) / R
    return np.where(t >= on, amp * np.sin(2 * np.pi * hz * t), 0.0)


def test_line_db_reads_the_level_of_the_requested_line():
    x = line(392.4, 0.1, on=0.0)[:9600]
    assert s.line_db(x, 392.4) == pytest.approx(-20.0, abs=1.6)  # Hann scalloping up to 1.4 dB
    assert s.line_db(x, 1000.0) < -60


def test_held_skips_the_attack_and_is_empty_for_silence():
    x = line(200.0, 0.2, on=0.1)
    assert len(s.held(x)) == int(s.HELD_S * R)
    assert len(s.held(np.zeros(R))) == 0


def test_sweep_reports_each_bar_re_the_16_foot_bar():
    files = []
    for k, ratio in enumerate(s.RATIOS):
        amp = 0.2 if k == 0 else 0.1  # every other bar 6 dB below the 16'
        files.append(line(s.NOTE_HZ * ratio, amp))
    rows = s.sweep(files)
    assert rows[0]["re_16_db"] == 0.0
    assert all(r["re_16_db"] == pytest.approx(-6.0, abs=2.0) for r in rows[1:])
    assert rows[3]["bar"] == "4'"


def test_a_silent_file_is_minus_240_not_an_error():
    rows = s.sweep([np.zeros(R // 2)] * 9)
    assert rows[0]["line_db"] == -240.0
