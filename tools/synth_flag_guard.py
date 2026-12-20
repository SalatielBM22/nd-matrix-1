#!/usr/bin/env python3
"""D22 guard verdict for the synth P-row flags, from versioned numbers only (no audio, no backup).

Reads ``docs/research/data/synth-filter-gain-clips.csv`` (16 Part A synth clips, score and signed
RMS delta of each flag set, D194 / D201) and ``firmware-parity-audit-programs.csv`` (384 programs,
RMS change of each audit variant) and prints, per variant:

* the D22 bar on the clips: mean score not worse than the default, no clip worse by more than
  ``SCORE_WORSE`` in score or ``RMS_WORSE_DB`` in absolute RMS delta;
* how the 384 programs move (count, sign, family).

The clip numbers are as committed (before D276, D326 and D336 changed the default chain); a
verdict here says what the committed evidence supports, not what a fresh run on current main
would give. The fresh run needs the local clips: ``tools/emu_vs_hw.py`` or
``tools/synth_validate.py run`` (see ``docs/research/synth-p-rows-clip-separation.md``).

Usage: ``python tools/synth_flag_guard.py [--variants synth-oracle,synth-filter-gain]``
"""

from __future__ import annotations

import argparse
import csv
import math
import statistics
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs" / "research" / "data"
CLIPS_CSV = DATA / "synth-filter-gain-clips.csv"
PROGRAMS_CSV = DATA / "firmware-parity-audit-programs.csv"
SCORE_WORSE = 0.3  # D22 bar of firmware-laws-parity-audit: no clip worse by more than this score
RMS_WORSE_DB = 3.0  # D22 bar of synth_validate: no clip's |RMS delta| grows by more than this
MOVED_DB = 0.05  # "moved" of firmware-parity-audit s2 (RMS part; tools/fw_parity_audit.py moved())
MOVED_HZ = 5.0  # "moved" centroid part
OVER_DB = 3.0  # "over" of firmware-parity-audit s2 (RMS part)
OVER_HZ = 500.0  # "over" centroid part
EPS = 1e-9  # absorbs binary-float noise so a change of exactly SCORE_WORSE (0.30) is allowed
# Clip-CSV variant column prefix -> audit-CSV variant id of the same flag set.
AUDIT_VARIANT = {"synth-oracle": "synth_oracle", "synth-filter-gain": "synth_filter_gain"}


def load_clips(path: Path = CLIPS_CSV) -> list[dict[str, str]]:
    with path.open(encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def clip_variants(rows: list[dict[str, str]]) -> list[str]:
    """Variant labels present in the clip CSV (``<label>_score`` columns), default excluded."""
    cols = rows[0].keys() if rows else []
    return [c[: -len("_score")] for c in cols if c.endswith("_score") and c != "default_score"]


def clip_verdict(rows: list[dict[str, str]], variant: str) -> dict[str, Any]:
    """D22 bar for ``variant`` against ``default`` over the clip rows."""
    n = len(rows)
    for r in rows:
        for col in ("default_score", "default_rms_db", f"{variant}_score", f"{variant}_rms_db"):
            if not math.isfinite(float(r[col])):
                raise ValueError(f"clip {r['clip']}: {col} is not finite ({r[col]!r})")
    base = [float(r["default_score"]) for r in rows]
    new = [float(r[f"{variant}_score"]) for r in rows]
    worse_score = [
        (r["clip"], b, s)
        for r, b, s in zip(rows, base, new, strict=True)
        if s - b > SCORE_WORSE + EPS
    ]
    worse_rms = [
        (r["clip"], float(r["default_rms_db"]), float(r[f"{variant}_rms_db"]))
        for r in rows
        if abs(float(r[f"{variant}_rms_db"])) - abs(float(r["default_rms_db"])) > RMS_WORSE_DB + EPS
    ]
    mean_base, mean_new = sum(base) / n, sum(new) / n
    abs_base = sum(abs(float(r["default_rms_db"])) for r in rows) / n
    abs_new = sum(abs(float(r[f"{variant}_rms_db"])) for r in rows) / n
    return {
        "variant": variant,
        "clips": n,
        "mean_score": (round(mean_base, 3), round(mean_new, 3)),
        "mean_abs_rms_db": (round(abs_base, 2), round(abs_new, 2)),
        "worse_score": worse_score,
        "worse_rms": worse_rms,
        "pass": mean_new <= mean_base and not worse_score and not worse_rms,
    }


def program_moves(path: Path, variant_id: str) -> dict[str, dict[str, float]]:
    """Per family: programs moved above ``MOVED_DB``, sign split, over ``OVER_DB``, median."""
    by_family: dict[str, list[float]] = {}
    with path.open(encoding="utf-8", newline="") as f:
        for r in csv.DictReader(f):
            if r["variant"] != variant_id:
                continue
            d, hz = float(r["d_rms_db"]), float(r["d_centroid_hz"])
            if abs(d) > MOVED_DB or abs(hz) > MOVED_HZ:
                by_family.setdefault(r["family"], []).append((d, hz))
    # Sign split and median use the RMS change; a centroid-only program counts in
    # "moved" and "over" but in neither "lower" nor "higher" when its RMS change is 0.
    return {
        fam: {
            "moved": len(v),
            "lower": sum(1 for d, _ in v if d < 0),
            "higher": sum(1 for d, _ in v if d > 0),
            "over": sum(1 for d, hz in v if abs(d) > OVER_DB or abs(hz) > OVER_HZ),
            "median": round(statistics.median(d for d, _ in v), 2),
        }
        for fam, v in sorted(by_family.items())
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--variants", default=",".join(AUDIT_VARIANT), help="comma separated labels")
    args = ap.parse_args(argv)
    rows = load_clips()
    known = clip_variants(rows)
    for label in args.variants.split(","):
        if label not in known:
            ap.error(f"unknown variant {label!r}; known: {', '.join(known)}")
        v = clip_verdict(rows, label)
        print(f"{label}: {'PASS' if v['pass'] else 'FAIL'} the D22 bar on {v['clips']} clips")
        print(f"  mean score {v['mean_score'][0]} -> {v['mean_score'][1]}")
        print(f"  mean |RMS delta| {v['mean_abs_rms_db'][0]} -> {v['mean_abs_rms_db'][1]} dB")
        for clip, b, s in v["worse_score"]:
            print(f"  score worse by more than {SCORE_WORSE}: {clip} {b} -> {s}")
        for clip, b, s in v["worse_rms"]:
            print(f"  |RMS| worse by more than {RMS_WORSE_DB} dB: {clip} {b:+.2f} -> {s:+.2f}")
        audit = AUDIT_VARIANT.get(label)
        if audit:
            for fam, m in program_moves(PROGRAMS_CSV, audit).items():
                print(f"  384 programs, {fam}: {m}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
