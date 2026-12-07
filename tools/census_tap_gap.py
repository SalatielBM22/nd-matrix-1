#!/usr/bin/env python3
"""Tap-coverage census of the 384 factory programs: native render against the live chain tap.

Inputs (all local, none committed): the chain census of `tools/program_rank_chain.py`
(`chain.jsonl`: one tap level per engine for one held key 60), the firmware expectation of
`tools/program_expect.py` (which engines the firmware lets sound at key 60), and one native
render per program (`ns4 render-patch ENTRY --note 60 --velocity 100 --frames 24000 --hold
12000 --wav DIR/<Bank>__<Name>.wav`, engine defaults of the checkout).

Convention of `tools/compare_core_lle.py` (lle-amp-stage addendum 9): mono mix, RMS over the
held window 0.0875 to 0.2375 s after the first sound, LLE host words `x` also stated in DAC
terms (`x` plus 6.02 dB). The chain taps are lane words, not the host: a PNO core 1 lane peak, a
PNO core 2 voice window peak, an SY ring peak, an SMP ring peak. The gap is therefore the
native peak over the held window against the tap peak in DAC terms, and the ranking removes
the median offset of each tap kind (the lane scales are known to differ per engine, D106, D113,
D189), so a program ranks high only when it is far from its own kind.

    python tools/census_tap_gap.py --chain chain.jsonl --expect expect.jsonl \
        --wav-dir wav --csv out.csv [--md out.md]

Provenance: EMPIRICAL (measurement script; thresholds below are conventions of this tool).
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import statistics
import sys
from pathlib import Path

import numpy as np
from compare_core_lle import onset_s, to_mono
from wav_stats import read_wav

#: Held window of the shared convention, seconds after the first sound.
HELD_FROM_S = 0.0875
HELD_TO_S = 0.2375
#: `x` to DAC terms: the DAC word is `fix(clip(2 x))`.
DAC_DB = 20.0 * math.log10(2.0)
#: A render or tap below this peak (dBFS) is silent. ASSUMED: far under any audible program.
SILENT_DB = -80.0
#: A native peak at or above this (linear) is clipped. A tap word at or above 0.5 clips the DAC.
NATIVE_CLIP = 0.99
TAP_CLIP = 0.5
#: Residual above this (dB, median removed) is "far". ASSUMED: about 2x the spread of a kind.
FAR_DB = 6.0
FLOOR = 1e-12


def db(x: float) -> float:
    """Amplitude `x` in dB, floored at -240 dB."""
    return 20.0 * math.log10(max(abs(x), FLOOR))


def file_stem(entry: str) -> str:
    """`Program/Bank A/Name.ns4p` -> `Bank_A__Name` (the render file name of the census)."""
    bank, name = entry.removeprefix("Program/").removesuffix(".ns4p").split("/", 1)
    return f"{bank}__{name}".replace(" ", "_")


def native_levels(mono: np.ndarray, rate: int) -> dict:
    """Peak and held-window RMS of a native render (`None` fields for silence)."""
    on = onset_s(mono, rate)
    peak = float(np.abs(mono).max()) if len(mono) else 0.0
    if on is None:
        return {
            "onset_s": None,
            "peak": peak,
            "peak_db": db(peak),
            "held_rms_db": None,
            "held_peak_db": None,
        }
    a, b = int((on + HELD_FROM_S) * rate), int((on + HELD_TO_S) * rate)
    seg = mono[a:b]
    rms = float(np.sqrt((seg**2).mean())) if len(seg) else 0.0
    hp = float(np.abs(seg).max()) if len(seg) else 0.0
    return {
        "onset_s": on, "peak": peak, "peak_db": db(peak),
        "held_rms_db": db(rms), "held_peak_db": db(hp),
    }  # fmt: skip


def taps_of(rec: dict) -> dict[str, float]:
    """Tap levels of one chain record in DAC dBFS, by tap name (absent tap: not listed).

    `pno1` and `pno2` are lane / window words (`peak` plus `DAC_DB`); `sy` is the SY ring peak of
    the return-path run; `smp` is already dBFS of the SMP ring tap (`smp_peak_dbfs`).
    """
    out: dict[str, float] = {}
    cen = rec.get("census") or {}
    for chip, name in (("PNO1", "pno1"), ("PNO2", "pno2")):
        c = (cen.get("chips") or {}).get(chip)
        if c is not None:
            out[name] = db(c["peak"]) + DAC_DB
    smp = cen.get("smp") or {}
    if smp.get("peak_dbfs") is not None:
        out["smp"] = float(smp["peak_dbfs"])
    elif smp.get("kind") == "silent":  # a measured all-zero capture, not an absent tap
        out["smp"] = db(0.0)
    sy = ((rec.get("audio") or {}).get("sy") or {}).get("peak")
    if sy is not None:
        out["sy"] = db(sy) + DAC_DB
    return out


def pick_tap(taps: dict[str, float], audible: dict[str, bool], engines: list[str]) -> str | None:
    """Tap that stands for the program: the loudest tap of an engine the firmware sounds.

    Engine to tap: organ -> pno1, synth -> pno2, sample -> sy, piano -> smp.
    """
    want = {"organ": "pno1", "synth": "pno2", "sample": "sy", "piano": "smp"}
    cands = [want[e] for e in engines if e in want and (audible.get(e, True))]
    cands = [t for t in cands if t in taps]
    return max(cands, key=lambda t: taps[t]) if cands else None


def flags_of(nat: dict, tap_db: float | None, tap_name: str | None, expect_any: bool) -> list[str]:
    """Flags of one program: silent, clipped, no tap."""
    f = []
    if nat["peak_db"] < SILENT_DB:
        f.append("native_silent")
    if nat["peak"] >= NATIVE_CLIP:
        f.append("native_clipped")
    if expect_any:
        if tap_name is None:
            f.append("no_tap")
        elif tap_db is not None and tap_db < SILENT_DB:
            f.append("tap_silent")
    # only the PNO core 1 lane is a host-scale word; the PNO core 2 window is the voice record
    # before the layer gain and the SY / SMP peaks are ring words, so a high value is no clip
    if tap_name == "pno1" and tap_db is not None and tap_db > db(TAP_CLIP) + DAC_DB - 0.01:
        f.append("tap_clipped")
    return f


def add_residuals(rows: list[dict]) -> None:
    """Fills `gap_db` (tap minus native held peak, DAC terms) and `resid_db` (median of the tap
    kind removed) of every row that has both levels and no silence flag."""
    for r in rows:
        hp = r["native_held_peak_db"]
        ok = r["tap_db"] is not None and hp is not None and hp > SILENT_DB
        ok = ok and r["tap_db"] > SILENT_DB
        r["gap_db"] = r["tap_db"] - hp if ok else None
    for kind in {r["tap"] for r in rows if r["gap_db"] is not None}:
        vals = [r["gap_db"] for r in rows if r["tap"] == kind and r["gap_db"] is not None]
        med = statistics.median(vals)
        for r in rows:
            if r["tap"] == kind and r["gap_db"] is not None:
                r["resid_db"] = r["gap_db"] - med
                r["kind_median_db"] = med
    for r in rows:
        r.setdefault("resid_db", None)
        r.setdefault("kind_median_db", None)
        if r["resid_db"] is not None and abs(r["resid_db"]) > FAR_DB:
            r["flags"].append("far")


def rank_key(r: dict) -> tuple:
    """Sort key: flagged silence first, then by |residual| descending."""
    hard = any(f in r["flags"] for f in ("tap_silent", "no_tap", "native_silent"))
    return (0 if hard else 1, -(abs(r["resid_db"]) if r["resid_db"] is not None else 0.0))


def build(chain: list[dict], expect: dict[str, dict], wav_dir: Path) -> list[dict]:
    """One row per chain record that has a native render."""
    rows = []
    for rec in chain:
        entry = rec["entry"]
        wav = wav_dir / f"{file_stem(entry)}.wav"
        if not wav.exists() or not rec.get("census"):
            continue
        data, rate = read_wav(wav.read_bytes())
        nat = native_levels(to_mono(data), rate)
        ex = expect.get(entry, {})
        audible = ex.get("audible", {})
        engines = [e for e in ("organ", "piano", "synth") if audible.get(e, True)]
        # a program with a SAMPLE layer is listed with the engine "sample" by the census record
        if (rec.get("audio") is not None) or "SY0" in (rec.get("chips") or []):
            engines = ["sample" if e == "synth" else e for e in engines]
        taps = taps_of(rec)
        name = pick_tap(taps, audible, engines)
        tap_db = taps.get(name) if name else None
        row = {
            "entry": entry,
            "engines": "+".join(engines),
            "tap": name,
            "tap_db": tap_db,
            "native_peak_db": nat["peak_db"],
            "native_held_peak_db": nat["held_peak_db"],
            "native_held_rms_db": nat["held_rms_db"],
            "native_onset_s": nat["onset_s"],
            "arp": bool(ex.get("arp")),
            "flags": [],
        }
        row["flags"] = flags_of(nat, tap_db, name, any(audible.values()) if audible else True)
        rows.append(row)
    add_residuals(rows)
    rows.sort(key=rank_key)
    return rows


def md_table(rows: list[dict], top: int) -> str:
    """Markdown table of the first `top` ranked rows."""
    head = "| # | Program | Engines | Tap | Tap dBFS (DAC) | Native held peak | Gap dB | Resid dB |"
    L = [head + " Flags |", "|---|---|---|---|---|---|---|---|---|"]

    def f(v: float | None) -> str:
        return "n/a" if v is None else f"{v:.1f}"

    for i, r in enumerate(rows[:top], 1):
        name = r["entry"].removeprefix("Program/").removesuffix(".ns4p")
        L.append(
            f"| {i} | {name} | {r['engines']} | {r['tap'] or '-'} | {f(r['tap_db'])} | "
            f"{f(r['native_held_peak_db'])} | {f(r['gap_db'])} | {f(r['resid_db'])} | "
            f"{' '.join(r['flags'])} |"
        )
    return "\n".join(L)


def load_jsonl(path: Path) -> list[dict]:
    """Records of a JSON lines file."""
    return [json.loads(x) for x in path.read_text("utf-8").splitlines() if x.strip()]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--chain", type=Path, required=True)
    ap.add_argument("--expect", type=Path, required=True)
    ap.add_argument("--wav-dir", type=Path, required=True)
    ap.add_argument("--csv", type=Path)
    ap.add_argument("--md", type=Path)
    ap.add_argument("--top", type=int, default=40)
    ns = ap.parse_args(argv)
    expect = {r["entry"]: r for r in load_jsonl(ns.expect)}
    rows = build(load_jsonl(ns.chain), expect, ns.wav_dir)
    if ns.csv:
        cols = [
            *("entry", "engines", "tap", "tap_db", "native_peak_db", "native_held_peak_db"),
            "native_held_rms_db",
            *("native_onset_s", "gap_db", "kind_median_db", "resid_db", "arp", "flags"),
        ]
        with ns.csv.open("w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh, lineterminator="\n")
            w.writerow(cols)
            for r in rows:
                w.writerow([" ".join(r[c]) if c == "flags" else r[c] for c in cols])
    text = md_table(rows, ns.top)
    if ns.md:
        ns.md.write_text(text + "\n", encoding="utf-8")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
