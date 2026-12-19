"""Tests for tools/clip_metrics.py (note-independent clip comparison)."""

from __future__ import annotations

import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import clip_metrics as cm  # noqa: E402

SR = 8000


def clicks(period_s: float, seconds: float, start: float = 0.1) -> np.ndarray:
    x = np.zeros(int(seconds * SR))
    t = start
    while t < seconds - 0.05:
        n = int(0.02 * SR)
        x[int(t * SR) : int(t * SR) + n] = np.hanning(n) * 0.8
        t += period_s
    return x


def test_envelope_period_finds_click_rate():
    env = cm.onset_envelope(clicks(0.5, 8.0), SR)
    assert abs(cm.envelope_period(env, cm.HOP_S) - 0.5) < 0.02


def test_envelope_period_none_for_silence():
    assert cm.envelope_period(cm.onset_envelope(np.zeros(SR * 2), SR), cm.HOP_S) is None


def test_phase_lag_is_emulator_minus_hardware():
    hw = cm.onset_envelope(clicks(0.5, 8.0, 0.1), SR)
    emu = cm.onset_envelope(clicks(0.5, 8.0, 0.2), SR)
    lag, corr = cm.phase_lag(hw, emu, cm.HOP_S, max_lag_s=0.25)
    assert abs(lag - 0.1) < 0.02 and corr > 0.5


def test_stable_mask_trims_after_changes_and_skips_empty():
    ivs = [{"start": 0.0, "end": 2.0, "keys": [60]}, {"start": 2.0, "end": 2.2, "keys": [60, 64]}]
    m = cm.stable_frames(3.0, 0.1, ivs, settle_s=0.3, min_len_s=0.5)
    t = np.arange(len(m)) * 0.1
    assert not m[t < 0.3].any() and m[(t > 0.4) & (t < 1.9)].all()
    assert not m[t > 2.0].any()  # short interval and empty tail excluded


def test_band_deltas_on_mask_sees_level_difference():
    t = np.arange(SR * 2) / SR
    hw = np.sin(2 * np.pi * 200 * t) + 0.5 * np.sin(2 * np.pi * 2000 * t)
    emu = np.sin(2 * np.pi * 200 * t)
    mask = np.ones(20, dtype=bool)
    d = cm.band_deltas(hw, emu, SR, mask, 0.1)
    assert d["presence_1500_3000"] < -20 and abs(d["low_120_400"]) < 3
    assert cm.band_deltas(hw, emu, SR, np.zeros(20, dtype=bool), 0.1) is None


def test_smoothing_merges_double_peaked_pulses_to_one_period():
    """Each pulse is two close bumps; the smoothed envelope still reads the 0.5 s rhythm."""
    x = clicks(0.5, 8.0) + np.roll(clicks(0.5, 8.0), int(0.03 * SR))
    smooth = cm.onset_envelope(x, SR)
    assert abs(cm.envelope_period(smooth, cm.HOP_S) - 0.5) < 0.02


def test_envelope_period_is_none_without_a_pulse():
    """A slowly varying envelope has no rhythm: not the lowest lag of the search range (0.08 s)."""
    rng = np.random.default_rng(1)
    walk = np.abs(np.diff(np.cumsum(rng.normal(0, 1, 1000)), prepend=0))
    assert cm.envelope_period(np.convolve(walk, np.ones(15) / 15, "same")) is None
