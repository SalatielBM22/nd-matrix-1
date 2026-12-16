#!/usr/bin/env python3
"""Per-engine spectral band comparison between native WAVs and LLE audio taps.

Reads native WAVs (`ns4 render-patch`, 48 kHz) and LLE audio (`lle_engine_run --wav` at
43,402.34375 Hz, `PNO1_tap.f32` lane, `PNO2_tap.f32` voice window at 86,804.6875 Hz, or
`smp_tap.f32` ring), aligns onsets, resamples to 48 kHz, and reports 8-band power shares
(native minus LLE, dB re total) plus third-octave shape error (`tools/compare_core_lle.py`).
Numbers only; no audio or firmware bytes are committed.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

import compare_core_lle as ccl
import numpy as np
from wav_stats import read_wav

BANDS = (
    ("20-100", 20.0, 100.0),
    ("100-250", 100.0, 250.0),
    ("250-500", 250.0, 500.0),
    ("500-1k", 500.0, 1000.0),
    ("1-2k", 1000.0, 2000.0),
    ("2-4k", 2000.0, 4000.0),
    ("4-8k", 4000.0, 8000.0),
    ("8-20k", 8000.0, 20000.0),
)
LLE_FRAME_RATE = 43402.34375
LLE_SYNTH_RATE = 86804.6875


def band_shares(x: np.ndarray, rate: int) -> dict[str, float]:
    """Power share in dB re total power for each of the 8 octave/sub-octave bands."""
    w = np.hanning(len(x))
    p = np.abs(np.fft.rfft(x * w)) ** 2
    f = np.fft.rfftfreq(len(x), 1.0 / rate)
    tot = max(float(p.sum()), 1e-24)
    return {
        n: float(10.0 * np.log10(max(float(p[(f >= lo) & (f < hi)].sum()) / tot, 1e-24)))
        for n, lo, hi in BANDS
    }


def treble_share(bands: dict[str, float]) -> float:
    """Combined 2..20 kHz power share in dB."""
    return float(10.0 * np.log10(sum(10.0 ** (bands[k] / 10.0) for k in ("2-4k", "4-8k", "8-20k"))))


def read_pno1_tap(data: bytes) -> tuple[np.ndarray, float]:
    """Decode `PNO1_tap.f32` (4 f32 words/pass = 2 stereo frames at 43,402.34375 Hz)."""
    n = len(data) // 16
    w = np.frombuffer(data[: 16 * n], dtype="<f4").reshape(n, 2, 2)
    return w.reshape(-1, 2).mean(axis=1).astype(np.float64), LLE_FRAME_RATE


def read_pno2_tap(data: bytes) -> tuple[np.ndarray, float]:
    """Decode `PNO2_tap.f32` (8 f32 words/pass = 4 stereo frames at 86,804.6875 Hz)."""
    n = len(data) // 32
    w = np.frombuffer(data[: 32 * n], dtype="<f4").reshape(n, 4, 2)
    return w.reshape(-1, 2).mean(axis=1).astype(np.float64), LLE_SYNTH_RATE


def read_ring_tap(data: bytes) -> tuple[np.ndarray, float]:
    """Decode `smp_tap.f32` (mono f32 ring at 43,402.34375 Hz, trimmed to active span)."""
    x = np.frombuffer(data[: 4 * (len(data) // 4)], dtype="<f4").astype(np.float64)
    nz = np.where(np.abs(x) > 1e-5)[0]
    if len(nz) == 0:
        return x, LLE_FRAME_RATE
    return x[int(nz[0]) : int(nz[-1]) + 1], LLE_FRAME_RATE


def active_slice(
    x: np.ndarray, fs: int, dur_s: float = 0.10, offset_s: float = 0.02
) -> np.ndarray | None:
    """Slice `[onset + offset_s, onset + offset_s + dur_s)` or `None` if silent/too short."""
    on = ccl.onset_s(x, fs)
    if on is None:
        return None
    a = int((on + offset_s) * fs)
    b = min(len(x), int((on + offset_s + dur_s) * fs))
    return x[a:b] if b > a + 256 else None


def compare_spectra(
    name: str,
    core_x: np.ndarray,
    core_fs: int,
    lle_x: np.ndarray,
    lle_fs: float,
    ring_mode: bool = False,
) -> dict[str, Any]:
    """Compare native `core_x` against `lle_x` (native minus LLE)."""
    lle_48 = ccl.resample_fft(lle_x, lle_fs, ccl.COMMON_RATE)
    if ring_mode:
        on_c = ccl.onset_s(core_x, core_fs)
        if on_c is None or len(lle_48) < 256:
            return {"name": name, "silent": True}
        sc = core_x[int(on_c * core_fs) : int(on_c * core_fs) + len(lle_48)]
        sl = lle_48[: len(sc)]
    else:
        sc = active_slice(core_x, core_fs)
        sl = active_slice(lle_48, ccl.COMMON_RATE)
        if sc is None or sl is None:
            return {"name": name, "silent": True}
    n = min(len(sc), len(sl))
    sc, sl = sc[:n], sl[:n]
    bc = band_shares(sc, ccl.COMMON_RATE)
    bl = band_shares(sl, ccl.COMMON_RATE)
    diff = {k: round(bc[k] - bl[k], 2) for k in bc}
    return {
        "name": name,
        "silent": False,
        "core_rms_db": round(ccl.db(float(np.sqrt((sc**2).mean()))), 1),
        "lle_rms_db": round(ccl.db(float(np.sqrt((sl**2).mean()))), 1),
        "diff_db": diff,
        "treble_diff_db": round(treble_share(bc) - treble_share(bl), 2),
        "shape": ccl.shape_error(sc, sl, ccl.COMMON_RATE),
    }


def load_lle_audio(path: Path, kind: str) -> tuple[np.ndarray, float]:
    """Load an LLE WAV or raw tap file according to `kind` (`wav`, `pno1`, `pno2`, `ring`)."""
    raw = path.read_bytes()
    if kind == "wav":
        x, _ = read_wav(raw)
        return x.mean(axis=1), LLE_FRAME_RATE
    if kind == "pno1":
        return read_pno1_tap(raw)
    if kind == "pno2":
        return read_pno2_tap(raw)
    if kind == "ring":
        return read_ring_tap(raw)
    raise ValueError(f"unknown LLE kind {kind!r}")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument(
        "--spec", type=Path, required=True, help="JSON list of {name, core_wav, lle_path, kind}"
    )
    ap.add_argument("--out", type=Path, help="Write JSON results here.")
    ns = ap.parse_args(argv)
    items = json.loads(ns.spec.read_text(encoding="utf-8"))
    results = []
    for it in items:
        xc, rc = read_wav(Path(it["core_wav"]).read_bytes())
        xl, rl = load_lle_audio(Path(it["lle_path"]), it["kind"])
        res = compare_spectra(
            it["name"], xc.mean(axis=1), rc, xl, rl, ring_mode=(it["kind"] == "ring")
        )
        results.append(res)
        if not res["silent"]:
            d = res["diff_db"]
            print(
                f"{res['name']:28s} | 1-2k={d['1-2k']:+5.1f} 2-4k={d['2-4k']:+5.1f} "
                f"4-8k={d['4-8k']:+5.1f} 8-20k={d['8-20k']:+5.1f} | "
                f"tr={res['treble_diff_db']:+5.1f} | shape={res['shape']['mean_abs_db']:.1f}"
            )
    if ns.out:
        ns.out.write_text(json.dumps(results, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
