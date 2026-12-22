#!/usr/bin/env python3
"""Compare a native render with an ``lle_engine_run`` WAV of the same note.

Usage: ``python tools/lle_native_fx.py LLE.wav NATIVE.wav [NATIVE.wav ...]``. Both sides are
level normalised over the note window, so the numbers compare colour and envelope, not the
unknown engine-to-DAC scale.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import numpy as np
from wav_stats import read_wav

# The note of `fx_native_render` and of the LLE runs: on at ARM tick 1,000, off at 7,000
# (24,000 ticks a second).
ON_S = 1000 / 24000
OFF_S = 7000 / 24000
BAND_LOW_HZ = 62.5
BANDS = 25  # third octaves, 62.5 Hz to 16 kHz
FLOOR_DB = 50.0  # bands this far under the reference's strongest band are not compared


def window(x: np.ndarray, rate: int, start_s: float, end_s: float) -> np.ndarray:
    """Samples of ``x`` (frames by channels) between two times."""
    return x[int(start_s * rate) : int(end_s * rate)]


def band_levels(x: np.ndarray, rate: int) -> np.ndarray:
    """Third-octave levels in dB relative to the whole window, both channels summed in power."""
    spectrum = np.abs(np.fft.rfft(x * np.hanning(len(x))[:, None], axis=0)) ** 2
    power = spectrum.sum(axis=1)
    freq = np.fft.rfftfreq(len(x), 1 / rate)
    edges = BAND_LOW_HZ * 2 ** ((np.arange(BANDS + 1) - 0.5) / 3)
    bands = np.array([power[(freq >= a) & (freq < b)].sum() for a, b in zip(edges, edges[1:])])
    return 10 * np.log10(bands / max(power.sum(), 1e-30) + 1e-30)


def spectrum_gap(reference: np.ndarray, other: np.ndarray, rate: int) -> float:
    """Mean absolute third-octave difference over the note window, in dB."""
    a = band_levels(window(reference, rate, ON_S, OFF_S), rate)
    b = band_levels(window(other, rate, ON_S, OFF_S), rate)
    keep = a > a.max() - FLOOR_DB
    return float(np.mean(np.abs(a[keep] - np.maximum(b[keep], a.max() - FLOOR_DB))))


def tail_db(x: np.ndarray, rate: int) -> float:
    """RMS after the key up relative to the RMS while the key is down, in dB."""
    held = np.mean(window(x, rate, ON_S, OFF_S) ** 2)
    after = np.mean(window(x, rate, OFF_S + 0.02, len(x) / rate) ** 2)
    return float(10 * np.log10((after + 1e-30) / (held + 1e-30)))


def width(x: np.ndarray, rate: int) -> float:
    """Left / right correlation while the key is down (1 = mono)."""
    left, right = window(x, rate, ON_S, OFF_S).T
    return float(left @ right / np.sqrt((left @ left) * (right @ right) + 1e-30))


def load(path: Path) -> tuple[np.ndarray, int]:
    x, rate = read_wav(path.read_bytes())
    return (x[:, None] if x.ndim == 1 else x).astype(np.float64), rate


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("lle", type=Path)
    ap.add_argument("native", type=Path, nargs="+")
    ns = ap.parse_args(argv)
    reference, rate = load(ns.lle)
    print(
        f"{ns.lle.name}: tail {tail_db(reference, rate):.1f} dB, L/R {width(reference, rate):+.3f}"
    )
    for path in ns.native:
        other, other_rate = load(path)
        if other_rate != rate:
            raise SystemExit(f"{path}: {other_rate} Hz against {rate} Hz")
        print(
            f"{path.name}: spectrum {spectrum_gap(reference, other, rate):.2f} dB, "
            f"tail {tail_db(other, rate):.1f} dB, L/R {width(other, rate):+.3f}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
