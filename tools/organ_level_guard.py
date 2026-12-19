"""Regression guard for an organ level default flip (D22, D334).

Reads `tools/emu_vs_hw.py` result JSONs (one per reference video) and judges a candidate variant
against the baseline `default` on the organ hardware clips with three rules:

1. **Score** (`--max-worse`, default 0.3): the mean gap score over the organ clips is not worse and
   no clip is worse by more than 0.3. The score is the mean absolute band delta *relative to each
   signal's own total*, so it does not see the level at all.
2. **Level**: the mean absolute RMS delta (emulator minus hardware, dB) over the organ clips is not
   worse. A level change moves only this column.
3. **Balance**, when piano clips of the same video are given with `--piano`: the organ minus piano
   RMS delta, per video. The unknown video gain cancels in it, so it is the one level measure that
   does not depend on the loudness of the upload. The candidate must not increase its absolute
   value in any video.

    uv run python tools/organ_level_guard.py --organ A.json --organ B.json \
        --piano Ap.json --piano Bp.json --candidate chain --json out.json

Provenance: EMPIRICAL (measurement script, no constant from the firmware).
"""

from __future__ import annotations

import argparse
import json
import statistics
import sys
from pathlib import Path
from typing import Any

Clips = dict[str, dict[str, dict[str, float]]]


def load_clips(path: str | Path, prefix: str | None = None) -> Clips:
    """`{segment id: {variant label: {score, rms}}}` of one `emu_vs_hw.py` result file."""
    doc = json.loads(Path(path).read_text(encoding="utf-8"))
    out: Clips = {}
    for seg in doc["segments"]:
        if prefix and not seg["id"].startswith(prefix):
            continue
        out[seg["id"]] = {
            v["label"]: {"score": float(v["score"]), "rms": float(v["rms_delta_db"])}
            for v in seg["variants"]
        }
    return out


def judge_clips(
    clips: Clips, candidate: str, baseline: str = "default", max_worse: float = 0.3
) -> dict[str, Any]:
    """Score and level rules over the clips that carry both variants."""
    rows = []
    for cid, variants in clips.items():
        if candidate in variants and baseline in variants:
            b, c = variants[baseline], variants[candidate]
            rows.append(
                {
                    "clip": cid,
                    "score_base": b["score"],
                    "score_cand": c["score"],
                    "rms_base": b["rms"],
                    "rms_cand": c["rms"],
                }
            )
    if not rows:
        raise ValueError(f"no clip carries both '{baseline}' and '{candidate}'")
    mean_base = statistics.fmean(r["score_base"] for r in rows)
    mean_cand = statistics.fmean(r["score_cand"] for r in rows)
    worst = max(r["score_cand"] - r["score_base"] for r in rows)
    abs_base = statistics.fmean(abs(r["rms_base"]) for r in rows)
    abs_cand = statistics.fmean(abs(r["rms_cand"]) for r in rows)
    return {
        "clips": rows,
        "mean_score_base": mean_base,
        "mean_score_cand": mean_cand,
        "worst_clip_worsening": worst,
        "mean_abs_rms_base": abs_base,
        "mean_abs_rms_cand": abs_cand,
        "score_ok": mean_cand <= mean_base and worst <= max_worse,
        "level_ok": abs_cand <= abs_base,
    }


def balance(
    organ: Clips, piano: Clips, candidate: str, baseline: str = "default"
) -> dict[str, Any]:
    """Organ minus piano RMS delta of one video (organ with `candidate`, piano at `baseline`)."""
    piano_rms = [v[baseline]["rms"] for v in piano.values() if baseline in v]
    organ_base = [v[baseline]["rms"] for v in organ.values() if baseline in v]
    organ_cand = [v[candidate]["rms"] for v in organ.values() if candidate in v]
    if not (piano_rms and organ_base and organ_cand):
        raise ValueError("balance needs piano and organ clips with the requested variants")
    p = statistics.fmean(piano_rms)
    base = statistics.fmean(organ_base) - p
    cand = statistics.fmean(organ_cand) - p
    return {
        "piano_rms_mean": p,
        "balance_base": base,
        "balance_cand": cand,
        "balance_ok": abs(cand) <= abs(base),
    }


def verdict(
    organ_files: list[str],
    piano_files: list[str],
    candidate: str,
    baseline: str = "default",
    max_worse: float = 0.3,
) -> dict[str, Any]:
    """All three rules over the given videos; `flip` is true only when every rule holds."""
    organ = [load_clips(p) for p in organ_files]
    merged: Clips = {}
    for clips in organ:
        merged.update(clips)
    out: dict[str, Any] = {
        "candidate": candidate,
        **judge_clips(merged, candidate, baseline, max_worse),
    }
    out["balance"] = [
        balance(o, load_clips(p), candidate, baseline)
        for o, p in zip(organ, piano_files, strict=False)
    ]
    out["flip"] = bool(
        out["score_ok"] and out["level_ok"] and all(b["balance_ok"] for b in out["balance"])
    )
    return out


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--organ", action="append", required=True, help="organ result JSON per video")
    p.add_argument("--piano", action="append", default=[], help="piano result JSON, same order")
    p.add_argument("--candidate", required=True, help="variant label to judge")
    p.add_argument("--baseline", default="default")
    p.add_argument("--max-worse", type=float, default=0.3)
    p.add_argument("--json", help="write the verdict here")
    args = p.parse_args(argv)
    result = verdict(args.organ, args.piano, args.candidate, args.baseline, args.max_worse)
    for r in result["clips"]:
        print(
            f"{r['clip']:<18} score {r['score_base']:.2f} -> {r['score_cand']:.2f}   "
            f"rms {r['rms_base']:+.1f} -> {r['rms_cand']:+.1f}"
        )
    print(
        f"mean score {result['mean_score_base']:.2f} -> {result['mean_score_cand']:.2f}, "
        f"worst clip {result['worst_clip_worsening']:+.2f}, mean |rms| "
        f"{result['mean_abs_rms_base']:.1f} -> {result['mean_abs_rms_cand']:.1f}"
    )
    for i, b in enumerate(result["balance"]):
        print(f"video {i}: organ minus piano {b['balance_base']:+.1f} -> {b['balance_cand']:+.1f}")
    print("FLIP" if result["flip"] else "KEEP DEFAULT")
    if args.json:
        Path(args.json).write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
