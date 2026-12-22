#!/usr/bin/env python3
"""Note proposals from the backs of the keys, independent of the audio.

One narrow band of rows just in front of the panel is averaged per frame into a luminance profile.
Against the per-column rest level of the clip (an upper percentile for darkening, a lower one for
brightening), a pressed white key darkens its own back segment and a pressed black key brightens an
adjacent white segment. A proposal is a key whose signal steps up
by more than a threshold and holds for two frames. Skin over the key is reported, not filtered:
warm light makes cream keys match the skin mask.

All thresholds are ASSUMED (set low on purpose: ``key_combine`` decides). The rule was debugged on
development windows only, but after its first version had scored 0 of 89 on the held-out video
(``docs/research/video-key-detector.md`` s10).
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import key_calibrate
import key_frames
import key_vision
import numpy as np

FPS = 30000 / 1001
REST_PERCENTILE = 70.0  # ASSUMED: rest level of a column for white presses, which darken it
BLACK_REST_PERCENTILE = 30.0  # ASSUMED: rest level for black presses, which brighten it
SKIN_REST_PERCENTILE = 10.0  # ASSUMED: usual skin share of a segment (cream keys match the mask)
FLICKER_KEYS = 9  # ASSUMED: white keys spanned by the local exposure estimate
WHITE_THRESHOLD = 4.0  # ASSUMED: luminance units (0..255) of darkening
BLACK_THRESHOLD = 7.0  # ASSUMED: luminance units of brightening next to a black key
NOISE_Z = 3.0  # ASSUMED: threshold also at least this many robust deviations of the key
MIN_FRAMES = 2  # ASSUMED: the rise holds for 67 ms
SHRINK = 0.12  # ASSUMED: share of a white segment cut at each side (key edges)


@dataclass(frozen=True)
class Region:
    midi: int
    is_black: bool
    x0: int
    x1: int


def key_regions(geo: key_vision.Geometry, width: int) -> dict[int, Region]:
    """Pixel columns of every key at the back: white keys lose the parts the black keys cover."""
    keys = {k.midi: k for k in key_vision.build_keys_geo(geo)}
    out: dict[int, Region] = {}
    for midi, k in sorted(keys.items()):
        left, right = k.x_center - k.x_half, k.x_center + k.x_half
        if not k.is_black:
            below, above = keys.get(midi - 1), keys.get(midi + 1)
            if below is not None and below.is_black:
                left = max(left, below.x_center + below.x_half)
            if above is not None and above.is_black:
                right = min(right, above.x_center - above.x_half)
            cut = SHRINK * (right - left)
            left, right = left + cut, right - cut
        x0, x1 = max(0, int(round(left * width))), min(width, int(round(right * width)))
        if x1 - x0 >= 3:
            out[midi] = Region(midi, k.is_black, x0, x1)
    return out


def read_band(
    media: Path, start_s: float, duration_s: float, band: tuple[float, float]
) -> tuple[list[float], np.ndarray, np.ndarray]:
    """Frame times, mean luminance per column and skin share per column of the band."""
    times: list[float] = []
    rows: list[np.ndarray] = []
    skin: list[np.ndarray] = []
    crop = (0.0, band[0], 1.0, band[1])
    for t, rgb in key_frames.iter_frames(media, start_s, duration_s, FPS, crop):
        times.append(t)
        rows.append(key_calibrate.luma(rgb).mean(axis=0))
        skin.append(key_vision.skin_mask(rgb, 0.0).mean(axis=0))
    return times, np.array(rows), np.array(skin)


def difference(rows: np.ndarray, wk_px: float, percentile: float = REST_PERCENTILE) -> np.ndarray:
    """``rows`` minus the rest level of each column, with the local exposure change removed."""
    rest = np.percentile(rows, percentile, axis=0)
    ratio = rows / (rest + 1.0)
    step = max(1, int(round(wk_px)))
    starts = range(0, rows.shape[1], step)
    centres = [s + (min(s + step, rows.shape[1]) - s) / 2 for s in starts]
    cells = np.stack([np.median(ratio[:, s : s + step], axis=1) for s in starts], axis=1)
    half = FLICKER_KEYS // 2
    local = np.stack(
        [np.median(cells[:, max(0, i - half) : i + half + 1], axis=1) for i in range(len(centres))],
        axis=1,
    )
    x = np.arange(rows.shape[1])
    gain = np.stack([np.interp(x, centres, row) for row in local])
    return rows - (rest + 1.0) * gain + 1.0


def signals(
    diff: np.ndarray, black_diff: np.ndarray, skin: np.ndarray, regions: dict[int, Region]
) -> tuple[dict[int, np.ndarray], dict[int, np.ndarray]]:
    """Press signal and skin share per key and frame.

    White: darkening of its own segment. Black: the larger brightening of the two neighbouring
    white segments.
    """
    seg = {m: np.median(diff[:, r.x0 : r.x1], axis=1) for m, r in regions.items()}
    lit = {m: np.median(black_diff[:, r.x0 : r.x1], axis=1) for m, r in regions.items()}
    cover = {m: skin[:, r.x0 : r.x1].mean(axis=1) for m, r in regions.items()}
    out: dict[int, np.ndarray] = {}
    occluded: dict[int, np.ndarray] = {}
    zero = np.zeros(len(diff))
    for m, r in regions.items():
        if not r.is_black:
            # not clipped at 0: a key held most of the clip has its pressed level as "rest"
            out[m], occluded[m] = -seg[m], cover[m]
            continue
        sides = [n for n in (m - 1, m + 1) if n in regions]
        out[m] = np.maximum.reduce([zero, *(lit[n] for n in sides)])
        occluded[m] = np.maximum.reduce([cover[m], *(cover[n] for n in sides)])
    return out, occluded


def rise(signal: np.ndarray) -> np.ndarray:
    """Mean of this and the next frame minus the mean of the three frames before."""
    after = (signal + np.append(signal[1:], signal[-1:])) / 2
    before = np.array([signal[max(0, i - 3) : i].mean() if i else signal[0]
                       for i in range(len(signal))])  # fmt: skip
    return after - before


def threshold(step: np.ndarray, is_black: bool) -> float:
    base = BLACK_THRESHOLD if is_black else WHITE_THRESHOLD
    return max(base, NOISE_Z * 1.4826 * float(np.median(np.abs(step))))


def remove_common_mode(
    steps: dict[int, np.ndarray], regions: dict[int, Region]
) -> dict[int, np.ndarray]:
    """Take out the step most white keys share: the camera (exposure), not a press.

    White signals measure darkening and black ones brightening, so the shared step has the
    opposite sign for the black keys, which only see a brightening frame.
    """
    common = np.median(np.stack([steps[m] for m, r in regions.items() if not r.is_black]), axis=0)
    return {
        m: s - np.maximum(-common, 0.0) if regions[m].is_black else s - common
        for m, s in steps.items()
    }


def onsets(signal: np.ndarray, step: np.ndarray, limit: float) -> list[int]:
    """One frame per run of ``step > limit``: where the signal jumps most (never frame 0)."""
    jump = np.diff(signal, prepend=signal[:1])
    out, start = [], None
    for i, a in enumerate(np.append(step > limit, False)):
        if a and start is None:
            start = i
        elif not a and start is not None:
            first = max(1, start)
            if first < i:
                out.append(first + int(np.argmax(jump[first:i])))
            start = None
    return out


def held_until(signal: np.ndarray, onset: int, floor: float) -> int:
    """Last frame from ``onset`` on which the signal stays above ``floor``."""
    last = onset
    while last + 1 < len(signal) and signal[last + 1] > floor:
        last += 1
    return last


def propose(
    times: Sequence[float],
    rows: np.ndarray,
    skin: np.ndarray,
    geo: key_vision.Geometry,
) -> list[dict[str, Any]]:
    """Proposals ``{midi, onset_s, offset_s, level, ratio, skin, black}`` sorted by time."""
    width = rows.shape[1]
    regions = key_regions(geo, width)
    wk_px = geo.wk * width
    black_diff = difference(rows, wk_px, BLACK_REST_PERCENTILE)
    sig, cover = signals(difference(rows, wk_px), black_diff, skin, regions)
    steps = remove_common_mode({m: rise(s) for m, s in sig.items()}, regions)
    out: list[dict[str, Any]] = []
    for m, r in regions.items():
        step = steps[m]
        limit = threshold(step, r.is_black)
        # warm light makes white keys look like skin: only skin above the key's usual share counts
        excess = np.clip(cover[m] - np.percentile(cover[m], SKIN_REST_PERCENTILE), 0.0, None)
        for i in onsets(sig[m], step, limit):
            after = sig[m][i : i + MIN_FRAMES]
            before = float(sig[m][max(0, i - 3) : i].mean())
            covered = float(excess[i : i + 4].max())
            if len(after) < MIN_FRAMES or after.min() - before < limit / 2:
                continue
            level = float(sig[m][i : i + 4].max() - before)
            out.append(
                {
                    "midi": m,
                    "onset_s": round(times[i], 3),
                    "offset_s": round(times[held_until(sig[m], i, before + limit / 2)], 3),
                    "level": round(level, 2),
                    "ratio": round(level / limit, 2),
                    "skin": round(covered, 2),
                    "black": int(r.is_black),
                }
            )
    return sorted(out, key=lambda e: (e["onset_s"], e["midi"]))
