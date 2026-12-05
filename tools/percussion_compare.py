"""Percussion effect of one engine: the same program rendered with percussion on and off.

For each engine (native core, LLE lane) the tool cuts three windows after the note onset and
reports, in dB, how much louder the "on" render is than the "off" render per band and at the
harmonics of the note. Percussion adds a decaying partial, so the first window should show the
largest difference and the last the smallest; an engine whose rows are all about 0 dB does not
model it.

    python tools/percussion_compare.py --core CORE_ON.wav CORE_OFF.wav \
        --lle LLE_ON.wav LLE_OFF.wav --f0 130.8128 [--json out.json]

`--f0` is the fundamental of the 16' bar (130.8128 Hz for note 60), so harmonic 2 is the 8', 4
the 4', 6 the 2 2/3' and 8 the 2'. Onset, resampling and band edges are those of
`compare_core_lle.py`; both renders of one engine use the onset of the "off" render.

Provenance: EMPIRICAL (measurement script). The window edges are conventions of this tool.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

import numpy as np
from compare_core_lle import (
    BANDS,
    COMMON_RATE,
    LLE_RATE,
    band_db,
    harmonic_db,
    onset_s,
    resample_fft,
    to_mono,
)
from wav_stats import read_wav

#: Windows after the onset, seconds: (start, end).
WINDOWS = [(0.0, 0.06), (0.06, 0.14), (0.14, 0.22)]
#: Harmonics of the 16' fundamental that are reported (8', 4', 2 2/3', 2').
LINES = [2, 4, 6, 8]


def on_minus_off(on: np.ndarray, off: np.ndarray, rate: int) -> list[dict]:
    """Per window: band and harmonic-line level of `on` minus `off`, dB; `f0` set by caller."""
    t0 = onset_s(off, rate)
    if t0 is None:
        raise ValueError("the off render is silent")
    rows = []
    for a, b in WINDOWS:
        i0, i1 = int((t0 + a) * rate), int((t0 + b) * rate)
        won, woff = on[i0:i1], off[i0:i1]
        if len(won) < int(0.02 * rate) or len(woff) != len(won):
            raise ValueError("render shorter than the analysis windows")
        bon, boff = band_db(won, rate), band_db(woff, rate)
        rows.append({"window_s": [a, b], "bands": {n: bon[n] - boff[n] for n, _, _ in BANDS}})
    return rows


def lines_on_minus_off(on: np.ndarray, off: np.ndarray, rate: int, f0: float) -> list[dict]:
    """Same windows as `on_minus_off`: level difference at the harmonics in `LINES`."""
    t0 = onset_s(off, rate)
    if t0 is None:
        raise ValueError("the off render is silent")
    out = []
    for a, b in WINDOWS:
        i0, i1 = int((t0 + a) * rate), int((t0 + b) * rate)
        hon = harmonic_db(on[i0:i1], rate, f0, max(LINES))
        hoff = harmonic_db(off[i0:i1], rate, f0, max(LINES))
        out.append({str(k): hon[k - 1] - hoff[k - 1] for k in LINES})
    return out


def load(path: Path, true_rate: float | None) -> np.ndarray:
    """Mono signal at `COMMON_RATE`; `true_rate` replaces the header rate (the LLE capture)."""
    x, hdr = read_wav(path.read_bytes())
    return resample_fft(to_mono(x), true_rate or hdr, COMMON_RATE)


def engine_report(on: Path, off: Path, true_rate: float | None, f0: float) -> list[dict]:
    a, b = load(on, true_rate), load(off, true_rate)
    bands = on_minus_off(a, b, COMMON_RATE)
    lines = lines_on_minus_off(a, b, COMMON_RATE, f0)
    return [{**r, "lines": ln} for r, ln in zip(bands, lines, strict=True)]


def render(reports: dict[str, list[dict]]) -> str:
    out = []
    for name, rows in reports.items():
        out.append(f"{name}: percussion on minus off (dB)")
        names = [n for n, _, _ in BANDS]
        out.append(
            "  window (s)    "
            + "".join(f"{n:>7}" for n in names)
            + "".join(f"  h{k:<4}" for k in LINES)
        )
        for r in rows:
            a, b = r["window_s"]
            cells = "".join(f"{r['bands'][n]:7.1f}" for n in names)
            cells += "".join(f"{r['lines'][str(k)]:7.1f}" for k in LINES)
            out.append(f"  {a:.2f}-{b:.2f}   {cells}")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--core", nargs=2, type=Path, metavar=("ON", "OFF"))
    ap.add_argument("--lle", nargs=2, type=Path, metavar=("ON", "OFF"))
    ap.add_argument("--lle-rate", type=float, default=LLE_RATE)
    ap.add_argument("--f0", type=float, required=True)
    ap.add_argument("--json", type=Path)
    ns = ap.parse_args(argv)
    if not (ns.core or ns.lle):
        ap.error("give --core and/or --lle")
    reports = {}
    if ns.core:
        reports["core"] = engine_report(*ns.core, None, ns.f0)
    if ns.lle:
        reports["lle"] = engine_report(*ns.lle, ns.lle_rate, ns.f0)
    print(render(reports))
    if ns.json:
        ns.json.write_text(json.dumps(reports, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
