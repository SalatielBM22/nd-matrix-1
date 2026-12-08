"""Tests for `tools/lle_band_compare.py` (synthetic arrays only, no firmware)."""

from __future__ import annotations

import math
import struct

import lle_band_compare as lbc
import numpy as np


def _sine(freq_hz: float, rate: float, n: int) -> np.ndarray:
    t = np.arange(n, dtype=np.float64) / rate
    return 0.5 * np.sin(2.0 * math.pi * freq_hz * t)


def test_read_pno1_and_pno2_taps_decode_stereo_frames() -> None:
    p1 = struct.pack("<4f", 0.2, 0.4, -0.2, 0.0)
    x1, r1 = lbc.read_pno1_tap(p1)
    assert r1 == lbc.LLE_FRAME_RATE
    assert np.allclose(x1, [0.3, -0.1])

    p2 = struct.pack("<8f", 0.1, 0.3, 0.5, 0.7, -0.1, -0.3, 0.0, 0.0)
    x2, r2 = lbc.read_pno2_tap(p2)
    assert r2 == lbc.LLE_SYNTH_RATE
    assert np.allclose(x2, [0.2, 0.6, -0.2, 0.0])


def test_band_shares_and_treble_share_isolate_tone_frequency() -> None:
    x = _sine(3000.0, 48000, 8192)
    b = lbc.band_shares(x, 48000)
    assert b["2-4k"] > -0.1
    assert b["20-100"] < -40.0
    assert lbc.treble_share(b) > -0.1


def test_compare_spectra_identical_tone_gives_zero_diff() -> None:
    x_core = (
        _sine(500.0, 48000.0, 24000) + _sine(1500.0, 48000.0, 24000) + _sine(3000.0, 48000.0, 24000)
    ) / 3.0
    x_lle = (
        _sine(500.0, lbc.LLE_FRAME_RATE, 21700)
        + _sine(1500.0, lbc.LLE_FRAME_RATE, 21700)
        + _sine(3000.0, lbc.LLE_FRAME_RATE, 21700)
    ) / 3.0
    res = lbc.compare_spectra("tone", x_core, 48000, x_lle, lbc.LLE_FRAME_RATE)
    assert res["silent"] is False
    assert abs(res["diff_db"]["1-2k"]) < 0.2
    assert abs(res["diff_db"]["2-4k"]) < 0.2
    assert res["shape"]["mean_abs_db"] < 0.5


def test_compare_spectra_reports_silent_when_lle_is_zero() -> None:
    x_core = _sine(440.0, 48000.0, 8000)
    x_lle = np.zeros(8000, dtype=np.float64)
    res = lbc.compare_spectra("silent", x_core, 48000, x_lle, lbc.LLE_FRAME_RATE)
    assert res == {"name": "silent", "silent": True}
