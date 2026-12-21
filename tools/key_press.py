"""Key press evidence: a key that moves down changes brightness where no skin covers it.

A top-down camera sees a pressed key sink and shade (white keys darker at their front, black keys
darker on top), while a finger that only rests on a key moves slowly. Per frame ``key_features``
returns, for every key region, the mean luminance of the non-skin pixels and the share of non-skin
pixels. ``press_delta`` compares the key before and after an audio onset (negative = darker after).
All thresholds are EMPIRICAL (see docs/research/video-key-detector.md).
"""

from __future__ import annotations

from collections.abc import Sequence

import key_vision
import numpy as np

# Region inside a key, as fractions: white keys use the middle 70 % of the width and the part of
# the crop below the black keys; black keys use the middle 60 % and the part above their bottom.
WHITE_X_SHARE = 0.7
BLACK_X_SHARE = 0.6
Y_MARGIN = 0.04


def key_regions(
    keys: Sequence[key_vision.Key], height: int, width: int, black_bottom: float, panel_strip: float
) -> dict[int, tuple[int, int, int, int]]:
    """MIDI -> (x0, x1, y0, y1) pixel rectangle used to read a key's brightness."""
    out: dict[int, tuple[int, int, int, int]] = {}
    top = panel_strip + Y_MARGIN
    for k in keys:
        share = BLACK_X_SHARE if k.is_black else WHITE_X_SHARE
        x0 = int(round((k.x_center - share * k.x_half) * width))
        x1 = int(round((k.x_center + share * k.x_half) * width))
        if k.is_black:
            y0, y1 = int(top * height), int((black_bottom - Y_MARGIN) * height)
        else:
            y0, y1 = int((black_bottom + Y_MARGIN) * height), int((1.0 - Y_MARGIN) * height)
        x0, x1 = max(0, x0), min(width, x1)
        if x1 - x0 >= 2 and y1 - y0 >= 2:
            out[k.midi] = (x0, x1, y0, y1)
    return out


def key_features(
    rgb: np.ndarray, regions: dict[int, tuple[int, int, int, int]], skin: np.ndarray
) -> tuple[np.ndarray, np.ndarray]:
    """Per region (in ``regions`` order): mean luminance of non-skin pixels, non-skin share."""
    lum_img = rgb.astype(np.float32) @ np.array([0.299, 0.587, 0.114], dtype=np.float32)
    free_img = ~skin
    lum = np.full(len(regions), np.nan, dtype=np.float32)
    free = np.zeros(len(regions), dtype=np.float32)
    for i, (x0, x1, y0, y1) in enumerate(regions.values()):
        f = free_img[y0:y1, x0:x1]
        n_free = int(f.sum())
        free[i] = n_free / f.size
        if n_free:
            lum[i] = float(lum_img[y0:y1, x0:x1][f].mean())
    return lum, free


def press_delta(
    times: Sequence[float],
    lum: np.ndarray,
    free: np.ndarray,
    onset_s: float,
    pre: tuple[float, float] = (-0.20, -0.04),
    post: tuple[float, float] = (0.02, 0.18),
    min_free: float = 0.3,
) -> float | None:
    """Mean luminance after the onset minus before it for one key (``lum``/``free`` over frames).

    Frames where less than ``min_free`` of the key is visible are ignored; ``None`` when either
    side has no valid frame.
    """
    t = np.asarray(times)
    ok = (free >= min_free) & np.isfinite(lum)
    a = ok & (t >= onset_s + pre[0]) & (t <= onset_s + pre[1])
    b = ok & (t >= onset_s + post[0]) & (t <= onset_s + post[1])
    if not a.any() or not b.any():
        return None
    return float(lum[b].mean() - lum[a].mean())
