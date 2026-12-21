"""Per-key-boundary line fit of the gaps between white keys (opt-in).

``key_calibrate`` maps all gaps with one affine per height (two bands, 5 to 8 px rms on the real
clips, ``video-key-detector.md`` s3.6). Here each white-key boundary gets its own line
``x(y) = a + b * y``, fitted with Theil-Sen (robust to a finger over part of the gap), so tilt
that differs from key to key is followed. Verified on synthetic images only
(``test_key_gaplines.py``); the gain on real frames is NOT measured.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

N_SLICES = 12  # ASSUMED: horizontal slices of the white-key zone
MIN_POINTS = 4  # ASSUMED: slices that must see a gap before it gets its own line
MIN_LINES = 8  # ASSUMED: same floor as key_calibrate.fit_front_gaps pairs
MATCH_WK = 0.35  # same match radius as key_calibrate.fit_front_gaps
MAX_RESIDUAL_WK = 0.1  # ASSUMED: median residual above this means the points are not one gap


@dataclass(frozen=True)
class GapLines:
    """Fitted boundaries, all as fractions of the crop (x of the width, y of the height)."""

    model: tuple[float, ...]  # table position of each boundary
    intercept: tuple[float, ...]  # observed x at y = 0
    slope: tuple[float, ...]  # observed x change per unit y
    top: float  # lines apply below this y (the black keys are above it)


def gap_points(profile: np.ndarray) -> list[float]:
    """Sub-pixel centres of the dark dips of one row profile (same threshold as the band fit)."""
    dip = np.convolve(profile, np.ones(21) / 21, mode="same") - profile
    out: list[float] = []
    for x in range(2, len(profile) - 2):
        if dip[x] > 6 and dip[x] >= dip[x - 2 : x + 3].max():
            weight = np.clip(dip[x - 2 : x + 3], 0, None)
            centre = float((weight * np.arange(x - 2, x + 3)).sum() / weight.sum())
            if not out or centre - out[-1] > 2:
                out.append(centre)
    return out


def _theil_sen(y: np.ndarray, x: np.ndarray) -> tuple[float, float, float]:
    """(intercept, slope, median absolute residual) of ``x = a + b y``."""
    i, j = np.triu_indices(len(y), 1)
    b = float(np.median((x[j] - x[i]) / (y[j] - y[i])))
    a = float(np.median(x - b * y))
    return a, b, float(np.median(np.abs(x - a - b * y)))


def fit_gap_lines(
    ref: np.ndarray, rows: tuple[int, int], c_left: float, wk: float
) -> GapLines | None:
    """One line per boundary ``c_left + j * wk`` (px) from ``ref`` rows; ``None`` when too few."""
    h, w = ref.shape
    bounds = c_left + wk * np.arange(-14 * 7, 14 * 7 + 1)
    bounds = bounds[(bounds > 0) & (bounds < w)]
    seen: dict[int, list[tuple[float, float]]] = {}
    edges = np.linspace(rows[0], rows[1], N_SLICES + 1).astype(int)
    for y0, y1 in zip(edges[:-1], edges[1:], strict=True):
        if y1 <= y0:
            continue
        nearest: dict[int, float] = {}  # one gap per boundary and slice
        for g in gap_points(ref[y0:y1].mean(axis=0)):
            j = int(np.argmin(np.abs(bounds - g)))
            off = abs(bounds[j] - g)
            if off < MATCH_WK * wk and off < abs(bounds[j] - nearest.get(j, np.inf)):
                nearest[j] = g
        for j, g in nearest.items():
            seen.setdefault(j, []).append(((y0 + y1) / 2, g))
    lines = []
    for j, pts in sorted(seen.items()):
        if len(pts) < MIN_POINTS:
            continue
        y, x = np.array(pts).T
        a, b, resid = _theil_sen(y, x)
        if resid <= MAX_RESIDUAL_WK * wk:
            lines.append((bounds[j] / w, a / w, b * h / w))
    if len(lines) < MIN_LINES:
        return None
    model, intercept, slope = (tuple(float(v) for v in col) for col in zip(*lines, strict=True))
    return GapLines(model, intercept, slope, rows[0] / h)


def unwarp_lines(lines: GapLines, x: float, y: float) -> float:
    """Observed point to table x: piecewise linear between the boundaries at height ``y``."""
    if y < lines.top:
        return x
    obs = np.array(lines.intercept) + np.array(lines.slope) * y
    if x < obs[0]:
        return float(x - obs[0] + lines.model[0])
    if x > obs[-1]:
        return float(x - obs[-1] + lines.model[-1])
    return float(np.interp(x, obs, lines.model))
