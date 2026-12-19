#!/usr/bin/env python3
"""Frozen validation split and paired bootstrap for note-source comparisons.

A note source (Transkun, Dettato, MuScriptor, a fine-tune) is judged by the gap score of the
emulator render against the hardware clip (``emu_vs_hw.py``, lower is better). The gap score
needs no note labels, so every hardware clip with a program is a validation example.

* ``split_clips``: deterministic split by program kind, never by note; the test part is frozen in
  ``docs/research/data/validation_split.json`` and never used for tuning.
* ``paired_bootstrap``: mean and confidence interval of the per-clip score difference A - B.
* ``verdict``: an improvement only when the interval excludes 0 **and** the mean beats the noise
  floor of the row (``NOISE_FLOOR``).

Design and numbers: ``docs/research/note-source-validation.md``.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import random
import statistics
import sys
from pathlib import Path
from typing import Any, Mapping, Sequence

# Clips held out per program kind (kinds as in ``clip_prep.classify_program`` plus ``piano``).
TEST_QUOTA = {"piano": 3, "organ": 2, "arp": 1}
# EMPIRICAL: mean absolute score difference between note sources of one clip (14 trial clips,
# docs/research/dettato-trial.md). Piano at its own velocities 1.42, piano at one velocity 0.26,
# the eight non-piano clips 2.4. A mean difference below the row's floor is not a result.
NOISE_FLOOR = {"piano_uniform": 0.26, "piano_own": 1.42, "nonpiano_own": 2.4}
BOOTSTRAP_N = 10000
CI = 0.95


def _rank(clip: str, seed: str) -> str:
    return hashlib.sha256(f"{seed}:{clip}".encode()).hexdigest()


def split_clips(
    kinds: Mapping[str, str], seed: str = "ns4-validation-1", quota: Mapping[str, int] | None = None
) -> dict[str, list[str]]:
    """``{"dev": [...], "test": [...]}``; per kind the ``quota`` lowest-hash clips go to test.

    A kind never gives its last clip to the test part, so no kind is left without a dev clip.
    Kinds not in the quota (mixed programs) stay in dev.
    """
    quota = TEST_QUOTA if quota is None else quota
    test: list[str] = []
    for kind, n in quota.items():
        members = sorted((c for c, k in kinds.items() if k == kind), key=lambda c: _rank(c, seed))
        test += members[: min(n, max(0, len(members) - 1))]
    dev = sorted(c for c in kinds if c not in test)
    return {"dev": dev, "test": sorted(test)}


def paired_bootstrap(
    a: Sequence[float],
    b: Sequence[float],
    n_boot: int = BOOTSTRAP_N,
    ci: float = CI,
    seed: int = 0,
) -> dict[str, float]:
    """Mean and percentile interval of ``a - b`` over clips (negative: A has the lower score)."""
    if len(a) != len(b) or not a:
        raise ValueError("need two equal-length, non-empty score lists")
    diffs = [x - y for x, y in zip(a, b)]
    rng = random.Random(seed)
    means = sorted(statistics.fmean(rng.choices(diffs, k=len(diffs))) for _ in range(n_boot))
    lo = means[int((1 - ci) / 2 * (n_boot - 1))]
    hi = means[int((1 + ci) / 2 * (n_boot - 1))]
    return {
        "n": len(diffs),
        "mean": round(statistics.fmean(diffs), 3),
        "lo": round(lo, 3),
        "hi": round(hi, 3),
    }


def verdict(result: Mapping[str, float], floor: float) -> str:
    """``a_better``, ``b_better`` or ``no_difference``.

    A side wins when the interval excludes 0 and the mean beats ``floor``.
    """
    if result["hi"] < 0 and abs(result["mean"]) > floor:
        return "a_better"
    if result["lo"] > 0 and abs(result["mean"]) > floor:
        return "b_better"
    return "no_difference"


def compare(
    a: Mapping[str, float], b: Mapping[str, float], clips: Sequence[str], row: str
) -> dict[str, Any]:
    """Paired comparison of two ``{clip: score}`` maps; clips missing from either are skipped."""
    used = [c for c in clips if c in a and c in b]
    res = paired_bootstrap([a[c] for c in used], [b[c] for c in used])
    return {
        "row": row,
        "floor": NOISE_FLOOR[row],
        "clips": used,
        **res,
        "verdict": verdict(res, NOISE_FLOOR[row]),
    }


def main(argv: Sequence[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("split", help="Write the frozen split from a {clip: kind} JSON.")
    s.add_argument("kinds")
    s.add_argument("--seed", default="ns4-validation-1")
    c = sub.add_parser("compare", help="Paired comparison of two {clip: score} JSON files.")
    c.add_argument("a")
    c.add_argument("b")
    c.add_argument("--split", required=True)
    c.add_argument("--part", choices=("dev", "test", "all"), default="dev")
    c.add_argument("--row", choices=sorted(NOISE_FLOOR), required=True)
    c.add_argument("--only", nargs="*", help="Restrict to these clips (for example the pianos).")
    a = ap.parse_args(argv)
    if a.cmd == "split":
        kinds = json.loads(Path(a.kinds).read_text(encoding="utf-8"))
        print(json.dumps({"seed": a.seed, **split_clips(kinds, a.seed)}, indent=1))
        return 0
    sp = json.loads(Path(a.split).read_text(encoding="utf-8"))
    clips = sp["dev"] + sp["test"] if a.part == "all" else sp[a.part]
    if a.only:
        clips = [x for x in clips if x in a.only]
    ra = json.loads(Path(a.a).read_text(encoding="utf-8"))
    rb = json.loads(Path(a.b).read_text(encoding="utf-8"))
    print(json.dumps(compare(ra, rb, clips, a.row)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
