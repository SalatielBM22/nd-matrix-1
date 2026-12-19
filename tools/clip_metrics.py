#!/usr/bin/env python3
"""Note-independent clip comparison for arpeggiator and pattern programs.

On an arp clip the audio onsets come from the arpeggiator, not from the player, so a note list
transcribed from the audio is not the key set (``docs/research/dettato-trial.md``). These
metrics need no note list:

* ``onset_envelope`` / ``envelope_period``: the rate of the rhythm (arp period);
* ``phase_lag``: where the emulator's pulses sit against the hardware's (positive = emulator late);
* ``stable_frames`` / ``band_deltas``: the spectrum on frames where the held key set did not
  change (so the same notes sound on both sides), emulator minus hardware, relative to each
  signal's total.
"""

from __future__ import annotations

from typing import Any, Sequence

import numpy as np
import video_ref

HOP_S = 0.01
SMOOTH_FRAMES = 3  # EMPIRICAL: Boxxx hardware clip, see onset_envelope
PERIOD_RANGE_S = (0.08, 2.0)
PEAK_FRACTION = 0.9  # EMPIRICAL: the first autocorrelation peak this close to the max wins
MIN_STABLE_AUDIO_S = 0.25
FLOOR = 1e-12


def onset_envelope(
    mono: np.ndarray, sr: int, hop_s: float = HOP_S, smooth: int = SMOOTH_FRAMES
) -> np.ndarray:
    """Positive change of the RMS envelope (spectral-flux stand-in) per ``hop_s`` frame.

    Smoothed over ``smooth`` frames: unsmoothed, the Boxxx hardware clip reads 1.07 s (two beats)
    and a dense emulator render reads 0.1 s; with 3 frames the hardware reads 0.54 s, the
    program's quarter note (112 BPM).
    """
    hop = max(1, int(round(hop_s * sr)))
    n = len(mono) // hop
    if n < 2:
        return np.zeros(0)
    rms = np.sqrt((mono[: n * hop].reshape(n, hop) ** 2).mean(axis=1))
    flux = np.maximum(np.diff(rms, prepend=rms[0]), 0.0)
    return np.convolve(flux, np.ones(smooth) / smooth, mode="same") if smooth > 1 else flux


def envelope_period(env: np.ndarray, hop_s: float = HOP_S) -> float | None:
    """Rhythm period (s) from the autocorrelation of ``env``, or None without a pulse."""
    if len(env) < 8 or env.max() <= 1e-9:
        return None
    x = env - env.mean()
    ac = np.correlate(x, x, mode="full")[len(x) - 1 :]
    lo, hi = int(PERIOD_RANGE_S[0] / hop_s), min(int(PERIOD_RANGE_S[1] / hop_s), len(ac) - 1)
    if hi <= lo or ac[0] <= 0:
        return None
    seg = ac[lo : hi + 1]
    if seg.max() <= 0.05 * ac[0]:
        return None
    for i, v in enumerate(seg):
        if (
            v >= PEAK_FRACTION * seg.max()
            and i > 0  # an edge value is the decay from lag 0, not a pulse
            and v >= seg[i - 1]
            and (i + 1 == len(seg) or v >= seg[i + 1])
        ):
            return round((lo + i) * hop_s, 4)
    return None


def phase_lag(
    hw: np.ndarray, emu: np.ndarray, hop_s: float = HOP_S, max_lag_s: float = 0.5
) -> tuple[float, float]:
    """``(lag_s, correlation)``: shift of ``emu`` that best matches ``hw`` (positive = emu late)."""
    n = min(len(hw), len(emu))
    a, b = hw[:n] - hw[:n].mean(), emu[:n] - emu[:n].mean()
    norm = float(np.sqrt((a * a).sum() * (b * b).sum())) + FLOOR
    best = (0, -2.0)
    for k in range(-int(max_lag_s / hop_s), int(max_lag_s / hop_s) + 1):
        c = float((a[: n - k] * b[k:]).sum() if k >= 0 else (a[-k:] * b[: n + k]).sum()) / norm
        if c > best[1]:
            best = (k, c)
    return round(best[0] * hop_s, 4), round(best[1], 3)


def stable_frames(
    duration_s: float,
    hop_s: float,
    intervals: Sequence[dict[str, Any]],
    settle_s: float = 0.3,
    min_len_s: float = 0.5,
) -> np.ndarray:
    """Frame mask of times inside a held-key interval, ``settle_s`` after its start."""
    n = int(np.ceil(duration_s / hop_s))
    t = np.arange(n) * hop_s
    mask = np.zeros(n, dtype=bool)
    for iv in intervals:
        if iv["keys"] and iv["end"] - iv["start"] >= min_len_s:
            mask |= (t >= iv["start"] + settle_s) & (t < iv["end"])
    return mask


def _band_rel_db(x: np.ndarray, sr: int) -> dict[str, float]:
    spec = np.abs(np.fft.rfft(x * np.hanning(len(x)))) ** 2
    freqs = np.fft.rfftfreq(len(x), 1.0 / sr)
    total = spec[1:].sum() + FLOOR
    return {
        name: 10 * np.log10(spec[(freqs >= lo) & (freqs < hi)].sum() / total + FLOOR)
        for name, lo, hi in video_ref.SPECTRAL_BANDS
    }


def band_deltas(
    hw: np.ndarray, emu: np.ndarray, sr: int, mask: np.ndarray, hop_s: float
) -> dict[str, float] | None:
    """Emulator minus hardware band level (dB re each total) over the masked frames only."""
    hop = int(round(hop_s * sr))
    take = [
        np.arange(i * hop, min((i + 1) * hop, len(hw), len(emu)))
        for i in np.flatnonzero(mask)
        if i * hop < min(len(hw), len(emu))
    ]
    if not take:
        return None
    idx = np.concatenate(take)
    if len(idx) < MIN_STABLE_AUDIO_S * sr:
        return None
    h, e = _band_rel_db(hw[idx], sr), _band_rel_db(emu[idx], sr)
    return {k: round(float(e[k] - h[k]), 2) for k in h}
