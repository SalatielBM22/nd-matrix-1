#!/usr/bin/env python3
"""Regression guard for a piano level default flip (D22, D331).

Reads ``tools/emu_vs_hw.py --out`` results of the piano hardware clips (replayed at the transcribed
velocities, ``--events-from transkun``) and compares one variant with the ``default`` variant:

* every clip must carry both variants (a missing row fails the guard);
* the mean gap score over all clips must not get worse (tolerance 0.005);
* no clip's gap score may get worse by more than 0.3;
* the mean absolute RMS error against the clip must not get worse.

A candidate that fails any line stays opt-in. Numbers only; no audio is read or written.

    uv run python tools/piano_level_guard.py check res.json res2.json --candidate piano-chain
    uv run python tools/piano_level_guard.py table res.json res2.json --out clips.json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

MAX_CLIP_WORSE = 0.3  # a clip's gap score may not rise by more than this
KEYS = ("rms_delta_db", "score")
SCORE_TOL = 0.005  # scores are rounded to 0.01; a mean change inside this is no change


def load_clips(paths: list[str]) -> dict[str, dict[str, dict[str, float]]]:
    """``{clip: {variant label: {rms_delta_db, score}}}`` merged over result files."""
    clips: dict[str, dict[str, dict[str, float]]] = {}
    for path in paths:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        for seg in data["segments"]:
            row = clips.setdefault(seg["id"], {})
            for var in seg["variants"]:
                new = {k: float(var[k]) for k in KEYS}
                old = row.setdefault(var["label"], new)
                if old != new:
                    raise ValueError(
                        f"conflicting measurements for clip {seg['id']!r} variant "
                        f"{var['label']!r}: {old} against {new} ({path})"
                    )
    return clips


def guard(
    clips: dict[str, dict[str, dict[str, float]]], candidate: str, baseline: str = "default"
) -> dict[str, Any]:
    """Guard verdict of ``candidate`` against ``baseline``; a clip lacking either row fails it."""
    rows = []
    missing = []
    for clip, variants in sorted(clips.items()):
        if candidate in variants and baseline in variants:
            b, c = variants[baseline], variants[candidate]
            rows.append(
                {
                    "clip": clip,
                    "d_score": round(c["score"] - b["score"], 3),
                    "rms_base": b["rms_delta_db"],
                    "rms_cand": c["rms_delta_db"],
                }
            )
        else:
            missing.append(clip)
    if not rows:
        raise ValueError(f"no clip has both {baseline!r} and {candidate!r}")
    n = len(rows)
    mean_d_score = sum(r["d_score"] for r in rows) / n
    worst = max(r["d_score"] for r in rows)
    abs_base = sum(abs(r["rms_base"]) for r in rows) / n
    abs_cand = sum(abs(r["rms_cand"]) for r in rows) / n
    checks = {
        "complete_coverage": not missing,
        "mean_score_not_worse": mean_d_score <= SCORE_TOL,
        "no_clip_worse_than_0.3": worst <= MAX_CLIP_WORSE,
        "mean_abs_rms_not_worse": abs_cand <= abs_base,
    }
    return {
        "candidate": candidate,
        "clips": rows,
        "missing": missing,
        "mean_d_score": round(mean_d_score, 3),
        "worst_d_score": worst,
        "mean_abs_rms_base": round(abs_base, 2),
        "mean_abs_rms_cand": round(abs_cand, 2),
        "checks": checks,
        "passes": all(checks.values()),
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check", help="guard verdict of one variant; exit 1 when it fails")
    c.add_argument("results", nargs="+")
    c.add_argument("--candidate", required=True)
    c.add_argument("--baseline", default="default")
    t = sub.add_parser("table", help="write the compact committed clip table")
    t.add_argument("results", nargs="+")
    t.add_argument("--out", required=True)
    a = ap.parse_args(argv)
    clips = load_clips(a.results)
    if a.cmd == "table":
        Path(a.out).write_text(json.dumps(clips, indent=1, sort_keys=True) + "\n", encoding="utf-8")
        return 0
    verdict = guard(clips, a.candidate, a.baseline)
    print(json.dumps(verdict, indent=1))
    return 0 if verdict["passes"] else 1


if __name__ == "__main__":
    sys.exit(main())
