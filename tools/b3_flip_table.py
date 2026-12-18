#!/usr/bin/env python3
"""Per-program table for the B3Wheels default-flip decision (D225): level and 2-8 kHz share of
native variants against the LLE `pno1` lane, one note (C4, velocity 100).

    python tools/b3_flip_table.py --ns4 target/release/ns4 --programs factory_programs \
        --lle-dir C:/tmp/leslie_census --tail C:/tmp/leslie_tail.bin --out table.csv

`--lle-dir` holds `w_NN/wav/pno-key_9000_pno1.wav` for the 16 B3 programs of
`docs/research/data/b3-leslie-tail-census.csv` in the order of its `summary.csv` (local only).
Convention of `compare_core_lle.py`: mono mix, RMS over 0.0875..0.2375 s after the first sound,
LLE DAC = host `x` + 6.02 dB, share = `10 log10(band energy 2-8 kHz / energy 20 Hz..21 kHz)`.

Provenance: EMPIRICAL (measurement script, thresholds are conventions, no firmware values).
"""

from __future__ import annotations

import argparse
import csv
import os
import subprocess
import sys
from pathlib import Path

import numpy as np
from wav_stats import read_wav

#: VERIFIED against `compare_core_lle.py` (`DAC = x + 6.02 dB`, held window 0.0875..0.2375 s).
DAC_OFFSET_DB = 6.02
WINDOW_S = (0.0875, 0.2375)
#: Since D225 `B3Wheels` takes the firmware level law on `ModelDefault`; the K = 1 variants pin
#: `--organ-level legacy` so their columns keep their pre-flip meaning.
NO_K = ["--organ-level", "legacy"]
LESLIE = ["--tone-source", "b3wheels", "--leslie", "firmware", "--leslie-ring", "advance"]
#: Variant name -> (ns4 flags, uses NS4_LESLIE_TAIL). `default` is the D225 default (B3Wheels + K),
#: `legacy_b3` the render before the flip.
VARIANTS: dict[str, tuple[list[str], bool]] = {
    "default": ([], False),
    "legacy_b3": (["--legacy-b3"], False),
    "b3w": (["--tone-source", "b3wheels", *NO_K], False),
    "b3w_k": (["--tone-source", "b3wheels", "--organ-level", "firmware"], False),
    "b3w_les": ([*LESLIE, *NO_K], False),
    "b3w_les_tail": ([*LESLIE, *NO_K], True),
    "b3w_les_k": ([*LESLIE, "--organ-level", "firmware"], False),
    "b3w_les_tail_k": ([*LESLIE, "--organ-level", "firmware"], True),
}


def held_metrics(mono: np.ndarray, rate: int, lle: bool) -> tuple[float, float] | None:
    """`(level dB DAC, 2-8 kHz share dB)` of the held window, or None for silence."""
    nz = np.flatnonzero(np.abs(mono) > 1e-9)
    if len(nz) == 0:
        return None
    t0 = nz[0] / rate if lle else 0.0
    seg = mono[int(round((t0 + WINDOW_S[0]) * rate)) : int(round((t0 + WINDOW_S[1]) * rate))]
    if len(seg) == 0 or not np.any(seg):
        return None
    rms = float(np.sqrt((seg**2).mean()))
    level = 20.0 * np.log10(rms + 1e-12) + (DAC_OFFSET_DB if lle else 0.0)
    p = np.abs(np.fft.rfft(seg * np.hanning(len(seg)))) ** 2
    f = np.fft.rfftfreq(len(seg), 1.0 / rate)
    tot = p[(f >= 20.0) & (f < 21000.0)].sum() + 1e-30
    band = p[(f >= 2000.0) & (f < 8000.0)].sum()
    return round(float(level), 2), round(float(10.0 * np.log10(max(band, 1e-30) / tot)), 2)


def wav_metrics(path: Path, lle: bool) -> tuple[float, float] | None:
    x, rate = read_wav(path.read_bytes())
    return held_metrics(x.mean(axis=1), rate, lle)


def render(ns4: str, prog: Path, variant: str, tail: str, wav: Path) -> None:
    flags, use_tail = VARIANTS[variant]
    env = os.environ.copy()
    env.pop("NS4_LESLIE_TAIL", None)
    if use_tail:
        env["NS4_LESLIE_TAIL"] = tail
    cmd = [ns4, "render-patch", str(prog), "--note", "60", "--velocity", "100", "--frames", "24000"]
    cmd += ["--hold", "12000", *flags, "--wav", str(wav)]
    subprocess.run(cmd, env=env, check=True, capture_output=True)


def summarize(rows: list[dict[str, str]], variant: str) -> dict[str, float]:
    """Mean and mean-absolute error of level and share against the LLE over the rows with one."""
    lv = [float(r[f"{variant}_level"]) - float(r["lle_level"]) for r in rows if r["lle_level"]]
    sh = [float(r[f"{variant}_share"]) - float(r["lle_share"]) for r in rows if r["lle_share"]]
    return {
        "n": float(len(lv)),
        "level_mean": float(np.mean(lv)),
        "level_mae": float(np.mean(np.abs(lv))),
        "share_mean": float(np.mean(sh)),
        "share_mae": float(np.mean(np.abs(sh))),
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--ns4", required=True)
    ap.add_argument("--programs", type=Path, required=True)
    ap.add_argument("--lle-dir", type=Path, required=True)
    ap.add_argument("--tail", required=True, help="NS4_LESLIE_TAIL file (tools/fx_leslie_tail.py)")
    ap.add_argument("--summary", type=Path, help="summary.csv of the census (entry, idx, model)")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--work", type=Path, default=Path("b3_flip_wav"))
    ap.add_argument("--extra", nargs="*", default=[], help="B3 programs without an LLE pno1 lane")
    a = ap.parse_args()
    a.work.mkdir(parents=True, exist_ok=True)
    jobs: list[tuple[str, Path | None]] = []
    if a.summary:
        for r in csv.DictReader(a.summary.open()):
            if r["model"] == "B3":
                d = a.lle_dir / f"w_{int(r['idx']):02d}" / "wav" / "pno-key_9000_pno1.wav"
                jobs.append((r["entry"], d))
    jobs += [(e, None) for e in a.extra]
    rows = []
    for entry, lle_wav in jobs:
        row: dict[str, str] = {"program": Path(entry).stem, "lle_level": "", "lle_share": ""}
        if lle_wav is not None and (m := wav_metrics(lle_wav, True)):
            row["lle_level"], row["lle_share"] = str(m[0]), str(m[1])
        for v in VARIANTS:
            w = a.work / f"{Path(entry).stem.replace(' ', '_')}_{v}.wav"
            render(a.ns4, a.programs / entry, v, a.tail, w)
            m = wav_metrics(w, False)
            row[f"{v}_level"], row[f"{v}_share"] = (str(m[0]), str(m[1])) if m else ("", "")
        rows.append(row)
    with a.out.open("w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)
    for v in VARIANTS:
        s = summarize(rows, v)
        print(
            f"{v:16} n={s['n']:.0f} level {s['level_mean']:+.2f} (MAE {s['level_mae']:.2f}) "
            f"share {s['share_mean']:+.2f} (MAE {s['share_mae']:.2f})"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
