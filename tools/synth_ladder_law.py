#!/usr/bin/env python3
"""Ladder24 stage `0x12549D`: panel cutoff knob to section pole and -3 dB corner (D238).

The pass maps the cutoff index `knob - 52` of a ladder layer to the linear ramp position
`p = 0.36083 + 0.0079301 (knob - 52)` (`docs/research/synth-env-oracle-trace.md` s7) and the
stage reads the coefficient rows of the 129 entry table at `p`
(`docs/research/data/synth-ladder-coef-table.csv`, `tools/synth_filter_ladder.py`).
Each of the four sections is `H(z) = (b + a z^-1) / (1 + c z^-1)` with the pole `-c` (row 2).
At the stage rate `2 F` (`F = 43,402.34 Hz`, four samples per pass of two frames, D116) the
section pole frequency is `-ln(-c) 2F / (2 pi)`, and the four section cascade (no feedback) has
its -3 dB corner `corner`. The panel law of every other stage is `13.75 Hz * 2^(knob / 12)`
(`fw_cutoff_env.rs`). The CSV prints the ratio of both to it.

    uv run python tools/synth_ladder_law.py            # prints the table
    uv run python tools/synth_ladder_law.py --csv docs/research/data/synth-ladder-law.csv
    uv run python tools/synth_ladder_law.py --check    # fails on drift against the committed CSV
"""

from __future__ import annotations

import argparse
import csv
import math
import struct
import sys
from pathlib import Path

import numpy as np

DATA = Path(__file__).resolve().parents[1] / "docs/research/data"
COEF_CSV = DATA / "synth-ladder-coef-table.csv"
LAW_CSV = DATA / "synth-ladder-law.csv"
# VERIFIED (docs/research/dsp-frame-rate.md, D211): the SY frame rate F = 44,444,000 / 1024.
FRAME_RATE_HZ = 44_444_000 / 1024
# VERIFIED (D116, docs/research/synth-super-lp24-clips.md s7): the stage sample rate is 2 F.
STAGE_RATE_HZ = 2 * FRAME_RATE_HZ
# VERIFIED (D207): ramp of the cutoff position over the index `knob - 52`.
RAMP_BASE, RAMP_STEP, RAMP_KNOB0 = 0.36083, 0.0079301, 52
KNOBS = (20, 30, 40, 52, 60, 64, 70, 80, 90, 100, 110, 117)
HEADER = [
    "knob",
    "panel_hz",
    "position",
    "pole_hz",
    "corner_hz",
    "pole_over_panel",
    "corner_over_panel",
]


def _float(word: str) -> float:
    return struct.unpack("<f", struct.pack("<I", int(word, 16)))[0]


def read_rows() -> list[list[float]]:
    """Rows `[row0, row1, row2]` as float lists (129 entries each)."""
    rows: list[list[float]] = [[], [], []]
    with COEF_CSV.open() as fh:
        for r in csv.DictReader(fh):
            for k, name in enumerate(("row0", "row1", "row2")):
                rows[k].append(_float(r[name]))
    return rows


def position(knob: float) -> float:
    """Ramp position of a cutoff knob (`R` of the pass control block, clipped at 0)."""
    return max(0.0, RAMP_BASE + RAMP_STEP * (knob - RAMP_KNOB0))


def coefficients(rows: list[list[float]], p: float) -> tuple[float, float, float]:
    """`(b, a, c)` interpolated at the position `p` (`0..0.992`)."""
    x = min(max(p, 0.0), 0.992) * 128
    i = int(x)
    fr = x - i
    return tuple(r[i] * (1 - fr) + r[i + 1] * fr for r in rows)  # type: ignore[return-value]


def pole_hz(c: float) -> float:
    """Section pole frequency at the stage rate for the row 2 coefficient `c` (pole `-c`)."""
    return -math.log(-c) / (2 * math.pi) * STAGE_RATE_HZ


def corner_hz(b: float, a: float, c: float) -> float:
    """-3 dB corner of the four section cascade (no feedback) at the stage rate."""
    w = np.linspace(1e-5, math.pi, 200_000)
    z = np.exp(-1j * w)
    h = np.abs((b + a * z) / (1 + c * z)) ** 4
    below = np.nonzero(h < h[0] / math.sqrt(2))[0]
    return float(w[below[0]] / (2 * math.pi) * STAGE_RATE_HZ) if below.size else float("nan")


def table(knobs: tuple[int, ...] = KNOBS) -> list[list[float]]:
    rows = read_rows()
    out = []
    for knob in knobs:
        panel = 13.75 * 2 ** (knob / 12)
        p = position(knob)
        b, a, c = coefficients(rows, p)
        fp, fc = pole_hz(c), corner_hz(b, a, c)
        out.append([knob, panel, p, fp, fc, fp / panel, fc / panel])
    return out


def format_row(row: list[float]) -> list[str]:
    return [f"{int(row[0])}"] + [
        f"{v:.4f}" if i == 2 else f"{v:.3f}" for i, v in enumerate(row[1:], 1)
    ]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--csv", help="write the table as CSV")
    ap.add_argument("--check", action="store_true", help="compare with the committed CSV")
    ns = ap.parse_args(argv)
    rows = [format_row(r) for r in table()]
    if ns.check:
        with LAW_CSV.open() as fh:
            have = list(csv.reader(fh))
        if have != [HEADER, *rows]:
            print("synth-ladder-law.csv drifted: rerun with --csv", file=sys.stderr)
            return 1
        return 0
    if ns.csv:
        with open(ns.csv, "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh, lineterminator="\n")
            w.writerow(HEADER)
            w.writerows(rows)
    for r in rows:
        print(" ".join(f"{v:>10}" for v in r))
    return 0


if __name__ == "__main__":
    sys.exit(main())
