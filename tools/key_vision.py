"""Top-down keyboard vision: which keys are under the player's fingertips.

Calibrated for the fixed overhead camera of the Nord Stage 4 Compact 73 demo video
(``_zksT69H30c``): frames are cropped to the keyboard strip (``DEFAULT_KEYBOARD_CROP``) and scaled
to 1920 px wide. All geometry constants are EMPIRICAL (measured by eye on that video, one frame,
±1 key) and are overridable. Detection is a candidate set (fingers resting on keys count), meant
to *confirm* audio-detected notes (``audio_notes.py``), not to replace them.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from typing import Any

import numpy as np

# Normalized crop (x0, y0, x1, y1) of the full frame holding the keys (EMPIRICAL, 3840x2160 video)
DEFAULT_KEYBOARD_CROP = (0.07, 0.78, 0.93, 0.98)
# Compact 73 spans E1..E7 (MIDI 28..100): 43 white keys
FIRST_MIDI = 28
N_WHITE = 43
# Keyboard left/right edges as fractions of the cropped width (EMPIRICAL: 48/1920, 1880/1920)
DEFAULT_EDGES = (0.025, 0.979)
# Fraction of crop height covered by black keys (EMPIRICAL: ~170/251)
BLACK_KEY_BOTTOM = 0.68
PANEL_STRIP = 0.11  # top strip of the crop showing the red panel edge

# One player has ten fingertips: a frame that marks more keys marks things that are not fingertips.
# The bound is that count, not fitted. EMPIRICAL check (video-key-detector.md s10.9, 4 fps): the
# median per clip is 6 to 10 on neutral-lit truth clips framed on their keys and 19 to 69 where the
# mask also takes warm-lit keys or what is below the keyboard; 2 neutral windows read 11 and 13.
MAX_FINGER_KEYS = 10

_WHITE_STEPS = (1, 2, 2, 1, 2, 2, 2)  # E->F, F->G, G->A, A->B, B->C, C->D, D->E


@dataclass(frozen=True)
class Key:
    midi: int
    is_black: bool
    x_center: float  # fraction of cropped width
    x_half: float  # half width, fraction of cropped width


def build_keys(edges: tuple[float, float] = DEFAULT_EDGES) -> list[Key]:
    """All 73 keys with horizontal extents (fractions of the cropped frame width)."""
    left, right = edges
    wk = (right - left) / N_WHITE
    keys: list[Key] = []
    midi = FIRST_MIDI
    for i in range(N_WHITE):
        keys.append(Key(midi, False, left + (i + 0.5) * wk, 0.5 * wk))
        step = _WHITE_STEPS[i % 7]
        if step == 2 and i < N_WHITE - 1:
            keys.append(Key(midi + 1, True, left + (i + 1.0) * wk, 0.3 * wk))
        midi += step
    return sorted(keys, key=lambda k: k.midi)


_WHITE_PCS = (0, 2, 4, 5, 7, 9, 11)
# Black key centre from the left edge of its octave's C, in white-key widths (C#, D#, F#, G#, A#).
LEGACY_BLACK_OFFSETS = (1.0, 2.0, 4.0, 5.0, 6.0)  # black keys on the white-key boundary (legacy)
# EMPIRICAL: measured on z0UQuhlwkWI frame 365 s (dark runs at y 800..840, 7 octaves, +-1 px);
# the Compact overlay at 1490 s and 1652 s agrees by eye (black labels on the black keys).
MEASURED_BLACK_OFFSETS = (0.64, 1.84, 3.61, 4.71, 5.86)


@dataclass(frozen=True)
class Geometry:
    """Keyboard geometry in fractions of the cropped frame width (scale free)."""

    name: str
    crop: tuple[float, float, float, float]
    c_midi: int  # a C whose left edge is ``c_left``
    c_left: float
    wk: float  # white key width
    midi_lo: int
    midi_hi: int
    black_offsets: tuple[float, ...] = MEASURED_BLACK_OFFSETS
    black_half: float = 0.3  # black key half width in white-key widths
    black_bottom: float = BLACK_KEY_BOTTOM
    panel_strip: float = PANEL_STRIP
    provenance: str = field(default="EMPIRICAL")
    # White keys are read at the key front, where the gaps between keys sit slightly off the
    # black-key fit (perspective): x_front = scale * x + shift, fractions of the crop width.
    front_affine: tuple[float, float] = (1.0, 0.0)
    # Tilted gaps: observed x = scale(y) * model x + shift(y), both linear in y between two bands.
    # (y_a, scale_a, shift_a, y_b, scale_b, shift_b), y and shift as fractions of the crop.
    front_warp: tuple[float, float, float, float, float, float] | None = None


def build_keys_geo(geo: Geometry) -> list[Key]:
    """Keys of ``geo`` whose centre lies inside the cropped frame."""
    keys: list[Key] = []
    for midi in range(geo.midi_lo, geo.midi_hi + 1):
        octave, pc = divmod(midi - geo.c_midi, 12)
        c_left = geo.c_left + octave * 7 * geo.wk
        if pc in _WHITE_PCS:
            x = c_left + (_WHITE_PCS.index(pc) + 0.5) * geo.wk
            half = 0.5 * geo.wk * geo.front_affine[0]
            x = geo.front_affine[0] * x + geo.front_affine[1]
            black = False
        else:
            x = c_left + geo.black_offsets[(1, 3, 6, 8, 10).index(pc)] * geo.wk
            half = geo.black_half * geo.wk
            black = True
        if 0.0 <= x <= 1.0:
            keys.append(Key(midi, black, x, half))
    return keys


def unwarp_x(geo: Geometry, x: float, y: float) -> float:
    """Map an observed point back to the top-fit key table (identity without ``front_warp``).

    The gaps between white keys are not vertical (perspective): below the black keys the observed
    x of a key edge moves linearly with y. Points in the black-key zone are returned unchanged.
    """
    w = geo.front_warp
    if w is None or y < geo.black_bottom:
        return x
    y_a, s_a, d_a, y_b, s_b, d_b = w
    t = min(1.0, max(0.0, (y - y_a) / (y_b - y_a))) if y_b != y_a else 0.0
    return (x - (d_a + t * (d_b - d_a))) / (s_a + t * (s_b - s_a))


GEOMETRIES: dict[str, Geometry] = {
    # Compact 73 (E1..E7), fixed overhead camera of _zksT69H30c: E1 left edge 0.025, 43 white keys
    # to 0.979 of the cropped width (EMPIRICAL, same hand measurement as DEFAULT_EDGES).
    "compact73_overhead": Geometry(
        "compact73_overhead",
        DEFAULT_KEYBOARD_CROP,
        24,
        0.025 - 2 * (0.979 - 0.025) / 43,
        (0.979 - 0.025) / 43,
        28,
        100,
    ),
    # HA88 (A0..C8) of z0UQuhlwkWI at 1080p: frame cut at both ends. C1 left edge at x = 25.3 px,
    # octave pitch 292 px (7 black-key pairs C#1..C#7, +-1 px) so wk = 41.714 px of 1920
    # (EMPIRICAL, frame 365 s; anchor C#1 = MIDI 25 from the 7 pairs and the left-hand notes 43/44).
    "ha88_overhead": Geometry(
        "ha88_overhead",
        (0.0, 0.78, 1.0, 0.98),
        24,
        25.3 / 1920,
        41.714 / 1920,
        23,
        106,
        black_bottom=0.52,
        panel_strip=0.0,
    ),
}


def skin_mask(rgb: np.ndarray, panel_strip: float = PANEL_STRIP) -> np.ndarray:
    """Boolean skin mask (red panel strip excluded). ``rgb`` is HxWx3 uint8."""
    im = rgb.astype(np.int16)
    r, g, b = im[..., 0], im[..., 1], im[..., 2]
    mask = (r > 110) & (r > g + 12) & (g > b - 5) & ((r - b) > 25) & ((r - b) < 140) & (g > 55)
    mask[: int(panel_strip * mask.shape[0]), :] = False
    return mask


def fingertips(
    mask: np.ndarray, min_height: float = 0.12, min_gap_px: int = 10
) -> list[tuple[int, int]]:
    """Fingertip candidates ``(x, y)``: local minima of the per-column topmost skin pixel.

    Thin vertical key-edge artefacts are removed by a 3 px column-run requirement.
    """
    h, w = mask.shape
    # require each column to have a solid skin run (>= min_height of height) to ignore edge lines
    solid = np.zeros_like(mask)
    run_min = max(3, int(min_height * h))
    # width filter: a 15-column window must hold >= 30 % skin (fingers wide, key edges 1-3 px)
    col_frac = mask.sum(axis=0) / h
    win = 15
    wide = np.convolve(col_frac, np.ones(win) / win, mode="same") >= 0.30
    for x in range(w):
        col = mask[:, x]
        if not wide[x] or col.sum() < run_min:
            continue
        ys = np.flatnonzero(col)
        solid[ys, x] = True
    top = np.full(w, h, dtype=np.int64)
    for x in range(w):
        ys = np.flatnonzero(solid[:, x])
        if ys.size:
            top[x] = int(ys[0])
    # smooth over 5 columns then pick local minima (fingers point toward the top of the frame)
    k = 5
    padded = np.pad(top.astype(np.float64), (k, k), mode="edge")
    smooth = np.convolve(padded, np.ones(2 * k + 1) / (2 * k + 1), mode="valid")
    tips: list[tuple[int, int]] = []
    for x in range(1, w - 1):
        if smooth[x] >= h - 1:
            continue
        window = smooth[max(0, x - min_gap_px) : x + min_gap_px + 1]
        if smooth[x] <= window.min() and smooth[x] < smooth[max(0, x - 1)] + 1e-9:
            if not tips or x - tips[-1][0] >= min_gap_px:
                tips.append((x, int(top[x])))
    return tips


def key_for_point(
    keys: list[Key], x_frac: float, y_frac: float, black_bottom: float = BLACK_KEY_BOTTOM
) -> Key | None:
    """Black key if the point is on the black-key zone inside a black key, else the white key."""
    if y_frac < black_bottom:
        for k in keys:
            if k.is_black and abs(x_frac - k.x_center) <= k.x_half:
                return k
    best: Key | None = None
    for k in keys:
        if not k.is_black and abs(x_frac - k.x_center) <= k.x_half:
            best = k
            break
    return best


def candidate_keys(
    rgb: np.ndarray,
    keys: list[Key] | None = None,
    black_bottom: float = BLACK_KEY_BOTTOM,
    panel_strip: float = PANEL_STRIP,
    unwarp: Callable[[float, float], float] | None = None,
) -> set[int]:
    """MIDI notes under detected fingertips in one cropped keyboard frame."""
    keys = keys or build_keys()
    mask = skin_mask(rgb, panel_strip)
    h, w = mask.shape
    out: set[int] = set()
    for x, y in fingertips(mask):
        xf = x / w if unwarp is None else unwarp(x / w, y / h)
        k = key_for_point(keys, xf, y / h, black_bottom)
        if k is not None:
            out.add(k.midi)
    return out


def mask_check(frame_candidates: Sequence[set[int]]) -> dict[str, Any]:
    """Whether the skin mask marks more keys per frame than one player's fingers can.

    ``over_marked`` means many candidates are not fingertips, so a confirmation built on them is
    not a reliable video check. ``False`` does not make the detector accurate (s10.4).
    """
    median = float(np.median([len(c) for c in frame_candidates])) if frame_candidates else 0.0
    return {"keys_marked_median": median, "over_marked": median > MAX_FINGER_KEYS}


def covered_keys(
    rgb: np.ndarray, keys: list[Key] | None = None, min_fraction: float = 0.2
) -> set[int]:
    """MIDI notes whose column is >= ``min_fraction`` covered by skin (hand footprint, superset)."""
    keys = keys or build_keys()
    mask = skin_mask(rgb)
    h, w = mask.shape
    y0 = int(PANEL_STRIP * h)
    out: set[int] = set()
    for k in keys:
        x0 = max(0, int((k.x_center - k.x_half) * w))
        x1 = min(w, int((k.x_center + k.x_half) * w))
        if x1 > x0 and mask[y0:, x0:x1].mean() >= min_fraction:
            out.add(k.midi)
    return out
