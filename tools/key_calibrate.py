"""Automatic keyboard calibration from a hand-free reference frame.

``reference_luma`` takes the per-pixel median of frames sampled over a clip (moving hands vanish),
``calibrate`` finds the black keys (dark runs in the black-key band), groups them into the 2-key
(C# D#) and 3-key (F# G# A#) groups, fits the octave pitch and offset by least squares and then fits
the gaps between white keys at the key front (affine term for the perspective). The absolute pitch
comes from the keyboard model: the number of complete 2-key groups says which C# is the first
(Compact 73 E1..E7 shows 6, an 88-key board with the whole frame shows 7 only when no end is cut).
When anything does not fit, ``calibrate`` returns ``None`` and callers use the manual preset.
"""

from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass

import key_vision
import numpy as np

BLACK_LUMA = 0.45  # a pixel is dark when below this share of the 95th luminance percentile
MIN_BLACK_BAND_ROWS = 6
MODELS = {"compact73": (28, 100), "ha88": (21, 108)}
_PAIR_SHARP = 37  # C#2 (first complete pair of the Compact 73)
# offsets of C# and F# from the left edge of their octave's C (white-key widths)
_C_SHARP, _F_SHARP = key_vision.MEASURED_BLACK_OFFSETS[0], key_vision.MEASURED_BLACK_OFFSETS[2]


@dataclass(frozen=True)
class Calibration:
    geometry: key_vision.Geometry
    n_black_runs: int
    n_pairs: int
    octave_px: float
    rms_px: float  # black-key centres against the fit
    front_rms_px: float | None  # white-key gaps against the front affine fit


def luma(rgb: np.ndarray) -> np.ndarray:
    return rgb.astype(np.float32) @ np.array([0.299, 0.587, 0.114], dtype=np.float32)


def reference_luma(frames: Iterable[np.ndarray]) -> np.ndarray:
    """Per-pixel median luminance of the frames."""
    return np.median(np.stack([luma(f) for f in frames]), axis=0)


def _runs(mask: np.ndarray, min_width: int) -> list[tuple[int, int]]:
    out, start = [], None
    for x, v in enumerate(np.append(mask, False)):
        if v and start is None:
            start = x
        elif not v and start is not None:
            if x - start >= min_width:
                out.append((start, x - 1))
            start = None
    return out


def black_band(ref: np.ndarray) -> tuple[int, int] | None:
    """Rows (y0, y1) where many separate dark runs exist (the black keys)."""
    dark = ref < BLACK_LUMA * np.percentile(ref, 95)
    counts = np.array([len(_runs(row, 4)) for row in dark])
    if counts.max() < 6:
        return None
    good = counts >= 0.6 * counts.max()
    best, cur_start, best_span = None, None, 0
    for y, g in enumerate(np.append(good, False)):
        if g and cur_start is None:
            cur_start = y
        elif not g and cur_start is not None:
            if y - cur_start > best_span:
                best_span, best = y - cur_start, (cur_start, y)
            cur_start = None
    return best if best and best_span >= MIN_BLACK_BAND_ROWS else None


def black_centers(ref: np.ndarray, band: tuple[int, int]) -> list[float]:
    """Centres (px) of the black keys from the dark columns in the middle of the band."""
    runs = black_runs(ref, band)
    return clean_centers([(a + b) / 2 for a, b in runs], [b - a + 1 for a, b in runs])


def black_runs(ref: np.ndarray, band: tuple[int, int]) -> list[tuple[int, int]]:
    """Dark column runs in the middle rows of the black-key band."""
    y0, y1 = band
    mid = ref[y0 + (y1 - y0) // 4 : y1 - (y1 - y0) // 4]
    dark = (mid < BLACK_LUMA * np.percentile(ref, 95)).mean(axis=0) > 0.6
    return _runs(dark, 4)


_OFFS = np.array(key_vision.MEASURED_BLACK_OFFSETS)  # C# D# F# G# A# from the C edge, in wk
_SIGMA = 0.22  # inlier distance, white-key widths (pattern differs by a few px between boards)


def clean_centers(centers: list[float], widths: list[float]) -> list[float]:
    """Drop runs whose width is far from the median (arm, shadow) and near-duplicates."""
    if not centers:
        return []
    med = float(np.median(widths))
    keep = [c for c, w in zip(centers, widths, strict=True) if 0.6 * med <= w <= 1.5 * med]
    out: list[float] = []
    for c in keep:
        if not out or c - out[-1] > 0.6 * med:
            out.append(c)
    return out


def fit_grid(centers: list[float], width: int) -> tuple[float, float, int, float, int] | None:
    """Fit black-key centres to the octave pattern.

    Returns (wk_px, C_left_px_of_first_pair_octave, n_complete_pairs, rms_px, n_inliers). A coarse
    search over the white-key width and the phase, then a least-squares refinement on the inliers.
    """
    x = np.asarray(centers, dtype=np.float64)
    if x.size < 8:
        return None
    gaps = np.diff(x)
    small = float(np.percentile(gaps, 25))
    wk0 = small / 1.15  # EMPIRICAL: the in-group gaps are 1.1 to 1.2 white keys
    best = (-1.0, 0.0, 0.0)
    for wk in wk0 * np.linspace(0.85, 1.15, 121):
        octave = 7 * wk
        b = np.linspace(0, octave, int(octave * 2), endpoint=False)
        pat = _OFFS * wk
        d = (x[None, :, None] - b[:, None, None] - pat[None, None, :] + octave / 2) % octave
        d = np.abs(d - octave / 2)  # distance to each pattern slot, modulo the octave
        score = np.exp(-((d.min(axis=2) / (_SIGMA * wk)) ** 2)).sum(axis=1)
        k = int(np.argmax(score))
        if score[k] > best[0]:
            best = (float(score[k]), float(wk), float(b[k]))
    _, wk, b = best
    octave = 7 * wk
    j = np.floor((x - b) / octave)
    rel = (x - b) - j * octave
    slot = np.argmin(np.abs(rel[:, None] - _OFFS[None, :] * wk), axis=1)
    err = rel - _OFFS[slot] * wk
    inl = np.abs(err) < _SIGMA * wk
    if inl.sum() < 8:
        return None
    # refine: x = b + wk * (7 j + off_slot)
    u = 7 * j[inl] + _OFFS[slot[inl]]
    wk, b = np.polyfit(u, x[inl], 1)
    rms = float(np.sqrt(np.mean((wk * u + b - x[inl]) ** 2)))
    have: dict[int, set[int]] = {}
    for jj, ss in zip(j[inl].astype(int), slot[inl], strict=True):
        have.setdefault(int(jj), set()).add(int(ss))
    margin = 0.7 * wk
    pairs = [
        jj
        for jj, ss in sorted(have.items())
        if ss & {0, 1} and margin < b + wk * (7 * jj + _OFFS[0]) < width - margin
    ]
    if not pairs:
        return None
    return float(wk), float(b + wk * 7 * pairs[0]), len(pairs), rms, int(inl.sum())


def anchor_midi(model: str, n_pairs: int) -> int | None:
    """MIDI of the first complete pair's C# for a model, or ``None`` when ambiguous."""
    lo, hi = MODELS[model]
    full = {"compact73": 6, "ha88": 7}[model]
    if n_pairs != full:
        return None
    return _PAIR_SHARP if model == "compact73" else 25 if hi - lo > 80 else None


def front_rows(band: tuple[int, int], h: int, lo: float, hi: float) -> tuple[int, int]:
    """Rows between ``lo`` and ``hi`` (0..1) of the space below the black keys."""
    span = h - band[1]
    return int(band[1] + lo * span), int(band[1] + hi * span)


def fit_front_gaps(
    ref: np.ndarray, rows: tuple[int, int], c_left: float, wk: float
) -> tuple[float, float, float] | None:
    """Affine map (scale, shift_px, rms_px) of the model white-key boundaries onto the dark gaps
    between white keys read in ``rows`` (below the black keys)."""
    h, w = ref.shape
    y0, y1 = rows
    if y1 - y0 < 4:
        return None
    prof = ref[y0:y1].mean(axis=0)
    base = np.convolve(prof, np.ones(21) / 21, mode="same")
    dip = base - prof
    gaps = [x for x in range(2, w - 2) if dip[x] > 6 and dip[x] >= dip[x - 2 : x + 3].max()]
    bounds = c_left + wk * np.arange(-14 * 7, 14 * 7 + 1)
    bounds = bounds[(bounds > 0) & (bounds < w)]
    pairs = []
    for g in gaps:
        j = int(np.argmin(np.abs(bounds - g)))
        if abs(bounds[j] - g) < 0.35 * wk:
            pairs.append((bounds[j], g))
    if len(pairs) < 8:
        return None
    m, g = np.array(pairs).T
    s, d = np.polyfit(m, g, 1)
    return float(s), float(d), float(np.sqrt(np.mean((s * m + d - g) ** 2)))


def calibrate(
    ref: np.ndarray, model: str, crop: tuple[float, float, float, float], name: str = "auto"
) -> Calibration | None:
    """Fit a ``Geometry`` to a reference frame; ``None`` when the image does not look like keys."""
    h, w = ref.shape
    band = black_band(ref)
    if band is None:
        return None
    centers = black_centers(ref, band)
    fit = fit_grid(centers, w)
    if fit is None:
        return None
    wk, x_first, n_pairs, rms, _n_in = fit
    if rms > 0.15 * wk:
        return None
    octave = 7 * wk
    midi0 = anchor_midi(model, n_pairs)
    if midi0 is None:
        return None
    c_left = x_first  # left edge of the C of the first complete pair octave
    # gaps are tilted: fit an upper and a lower band, interpolate in y (``Geometry.front_warp``)
    ra, rb = front_rows(band, h, 0.08, 0.40), front_rows(band, h, 0.55, 0.88)
    fa = fit_front_gaps(ref, ra, c_left, wk)
    fb = fit_front_gaps(ref, rb, c_left, wk)
    affine = (1.0, 0.0)
    front_rms = None
    warp = None
    if fa is not None and fb is not None:
        ya, yb = (ra[0] + ra[1]) / 2 / h, (rb[0] + rb[1]) / 2 / h
        warp = (ya, fa[0], fa[1] / w, yb, fb[0], fb[1] / w)
        front_rms = max(fa[2], fb[2])
    else:
        front = fa or fit_front_gaps(ref, front_rows(band, h, 0.08, 0.88), c_left, wk)
        if front is not None:
            affine = (front[0], front[1] / w)
            front_rms = front[2]
    lo, hi = MODELS[model]
    geo = key_vision.Geometry(
        name=name,
        crop=crop,
        c_midi=midi0 - 1,
        c_left=c_left / w,
        wk=wk / w,
        midi_lo=lo - 5,
        midi_hi=hi + 5,
        black_bottom=band[1] / h,
        panel_strip=0.5 * band[0] / h,
        provenance="EMPIRICAL",
        front_affine=affine,
        front_warp=warp,
    )
    return Calibration(geo, len(centers), n_pairs, octave, rms, front_rms)
