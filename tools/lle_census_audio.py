#!/usr/bin/env python3
"""Level, third-octave colour, tail and stereo width of one census render, and the gap between a
native and an oracle render (`lle_full_census.py`).

Windows on the shared time axis: `held` runs from 30 ms after the note on to the note off, `tail`
from 20 ms after the note off to the end of the render. EMPIRICAL: measurement choices, not
hardware constants. Gaps are always native minus oracle.
"""

from __future__ import annotations

import struct
from pathlib import Path

import lle_full_census as fc
import numpy as np

RATE = 43_402.34375
TICKS_PER_SECOND = 24_000.0
#: Third-octave band centres, 31 Hz to 16 kHz.
CENTRES = tuple(1000.0 * 2.0 ** (k / 3.0) for k in range(-15, 13))
#: Signed colour is summed over these ranges (Hz).
REGIONS = {
    "low": (25.0, 225.0),
    "mid": (225.0, 2250.0),
    "high": (2250.0, 9000.0),
    "air": (9000.0, 18000.0),
}
SILENT_DB = -90.0
TAIL_FLOOR_DB = -80.0
#: A dry tail this far under the held level means the source stops at the note off. EMPIRICAL:
#: organ dry tails read -30 to -80 dB and differ only by release length (2026-12-22 census).
DRY_STOPPED_DB = -25.0
#: Side over mid under this reads as mono. EMPIRICAL: organ renders at -36 and -54 dB are both
#: mono (side under 0.1% of the mid power), and their 17 dB difference is not a gap (2026-12-22).
WIDTH_FLOOR_DB = -30.0
#: `colour9` counts the bands below this (Hz): above it the firmware routing's oracle carries
#: content the census cannot attribute (`docs/research/native-vs-lle-full-sound.md` s3). EMPIRICAL.
TOP_BAND_HZ = 9000.0
#: A band counts when either side holds more than the oracle's strongest band minus this.
BAND_RANGE_DB = 45.0
BAND_FLOOR_DB = 60.0


def frame_of_tick(tick: int) -> int:
    return round(tick / TICKS_PER_SECOND * RATE)


HELD = (frame_of_tick(fc.NOTE_ON) + round(0.030 * RATE), frame_of_tick(fc.NOTE_OFF))
TAIL = (frame_of_tick(fc.NOTE_OFF) + round(0.020 * RATE), frame_of_tick(fc.TICKS))


def read_wav(path: Path) -> np.ndarray:
    """Frames of a stereo 32-bit float WAV, shape `(n, 2)`."""
    b = Path(path).read_bytes()
    if b[:4] != b"RIFF" or b[8:12] != b"WAVE":
        raise ValueError(f"{path}: not a WAV file")
    at, fmt, data = 12, None, None
    while at + 8 <= len(b):
        tag, size = b[at : at + 4], struct.unpack_from("<I", b, at + 4)[0]
        body = b[at + 8 : at + 8 + size]
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", body)
        elif tag == b"data":
            data = body
        at += 8 + size + (size & 1)
    if fmt is None or data is None or (fmt[0], fmt[1], fmt[5]) != (3, 2, 32):
        raise ValueError(f"{path}: expected stereo 32-bit float")
    return np.frombuffer(data, dtype="<f4").reshape(-1, 2).astype(np.float64)


def db(power: float, floor: float = -200.0) -> float:
    return max(10.0 * np.log10(power), floor) if power > 0 else floor


def band_powers(x: np.ndarray) -> np.ndarray:
    """Power per third-octave band of both channels of `x` (Hann window)."""
    w = np.hanning(len(x))[:, None]
    spec = (np.abs(np.fft.rfft(x * w, axis=0)) ** 2).sum(axis=1)
    f = np.fft.rfftfreq(len(x), 1.0 / RATE)
    edge = 2.0 ** (1.0 / 6.0)
    return np.array([spec[(f >= c / edge) & (f < c * edge)].sum() for c in CENTRES])


def measure(x: np.ndarray) -> dict:
    """`level` (held RMS, dBFS), `tail` (dB under the held level), `width` (side over mid, dB)
    and `bands` (dB under the total held power)."""
    held, tail = x[HELD[0] : HELD[1]], x[TAIL[0] : TAIL[1]]
    if len(held) == 0 or len(tail) == 0:
        raise ValueError(f"render too short: {len(x)} frames")
    power = float(np.mean(held**2))
    level = db(power)
    mid = float(np.mean(((held[:, 0] + held[:, 1]) / 2.0) ** 2))
    side = float(np.mean(((held[:, 0] - held[:, 1]) / 2.0) ** 2))
    bands = band_powers(held)
    total = bands.sum()
    return {
        "level": level,
        "tail": max(db(float(np.mean(tail**2))) - level, TAIL_FLOOR_DB),
        "width": db(side / mid, WIDTH_FLOOR_DB) if mid > 0 else 0.0,
        "bands": np.array([db(p / total) if total > 0 else -200.0 for p in bands]),
    }


def silent(m: dict) -> bool:
    return m["level"] <= SILENT_DB


def band_gap(native: dict, oracle: dict) -> tuple[np.ndarray, np.ndarray]:
    """Native minus oracle per band, and which bands count. Both sides are floored at
    `BAND_FLOOR_DB` under the oracle's strongest band so an empty band cannot dominate."""
    top = oracle["bands"].max()
    n = np.maximum(native["bands"], top - BAND_FLOOR_DB)
    o = np.maximum(oracle["bands"], top - BAND_FLOOR_DB)
    return n - o, np.maximum(n, o) > top - BAND_RANGE_DB


def colour(gap: np.ndarray, counted: np.ndarray) -> dict:
    """Mean absolute band gap (all bands, and below `TOP_BAND_HZ`), and the signed mean per region
    (0 when no band counts)."""
    f = np.array(CENTRES)
    low = counted & (f < TOP_BAND_HZ)
    out = {
        k: float(np.abs(gap[sel]).mean()) if sel.any() else 0.0
        for k, sel in (("colour", counted), ("colour9", low))
    }
    for name, (lo, hi) in REGIONS.items():
        sel = counted & (f >= lo) & (f < hi)
        out[name] = float(gap[sel].mean()) if sel.any() else 0.0
    return out


def compare(native: dict, oracle: dict) -> dict:
    """Gaps of two [`measure`] results, native minus oracle."""
    gap, counted = band_gap(native, oracle)
    return {
        "level": native["level"] - oracle["level"],
        "tail": native["tail"] - oracle["tail"],
        "width": native["width"] - oracle["width"],
        **colour(gap, counted),
    }


def effect_share(native_wet, native_dry, oracle_wet, oracle_dry) -> dict:
    """How much of the wet gap the effects add: (native wet minus dry) minus (oracle wet minus
    dry). Each side is compared with itself, so the unknown absolute scale cancels. When both dry
    sources stop at the note off, the wet tail is the effects' own and its gap is the tail share
    (a difference against two near-silent dry tails would only measure the release lengths)."""
    out = {
        k: (native_wet[k] - native_dry[k]) - (oracle_wet[k] - oracle_dry[k])
        for k in ("level", "tail", "width")
    }
    if max(native_dry["tail"], oracle_dry["tail"]) < DRY_STOPPED_DB:
        out["tail"] = native_wet["tail"] - oracle_wet["tail"]
    wet, counted = band_gap(native_wet, oracle_wet)
    dry, counted_dry = band_gap(native_dry, oracle_dry)
    out.update(colour(wet - dry, counted & counted_dry))
    return out
