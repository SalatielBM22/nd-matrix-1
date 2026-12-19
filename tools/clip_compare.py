#!/usr/bin/env python3
"""Source agreement and the "does the pack beat the best single source" verdict.

``onset_f1`` scores a note list against a reference (same MIDI number, onset within the
tolerance, one-to-one); ``agreement_matrix`` applies it to every pair of sources of a clip.
``verdict`` compares the gap scores of the raw sources (``RAW``: Transkun, Dettato, MuScriptor)
with those of the ``clip_prep`` pack (``PACK``: consensus, held keys).
"""

from __future__ import annotations

from typing import Any, Sequence

TOL_S = 0.05  # same tolerance as the Dettato trial's Boxxx onset F1
RAW = ("transkun", "dettato", "muscriptor")
PACK = ("consensus", "held_keys")
WIN_MARGIN = 0.25  # ASSUMED: one run per clip, so a gap-score difference under this is not a win


def onset_f1(
    ref: Sequence[dict[str, Any]],
    est: Sequence[dict[str, Any]],
    tol: float = TOL_S,
    pitch: bool = True,
) -> dict[str, float]:
    """Greedy one-to-one onset match; ``pitch=False`` ignores the MIDI number."""
    used: set[int] = set()
    tp = 0
    for r in sorted(ref, key=lambda e: e["onset_s"]):
        best, best_d = None, tol + 1e-9
        for i, e in enumerate(est):
            if i in used or (pitch and e["midi"] != r["midi"]):
                continue
            d = abs(e["onset_s"] - r["onset_s"])
            if d <= best_d:
                best, best_d = i, d
        if best is not None:
            used.add(best)
            tp += 1
    p = tp / len(est) if est else 0.0
    rec = tp / len(ref) if ref else 0.0
    f1 = 2 * p * rec / (p + rec) if p + rec else 0.0
    return {
        "tp": tp,
        "n_ref": len(ref),
        "n_est": len(est),
        "precision": round(p, 3),
        "recall": round(rec, 3),
        "f1": round(f1, 3),
    }


def agreement_matrix(
    streams: dict[str, list[dict[str, Any]]], tol: float = TOL_S
) -> dict[str, dict[str, float]]:
    """Pairwise onset F1 with pitch (symmetric in F1) between the sources of one clip."""
    return {a: {b: onset_f1(streams[a], streams[b], tol)["f1"] for b in streams} for a in streams}


def verdict(scores: dict[str, float]) -> dict[str, Any]:
    """Best raw source against best pack source by gap score (lower is better).

    ``delta`` is best pack minus best raw (negative = the pack is better); it is a win only
    when at least ``WIN_MARGIN`` better. Both sides are a per-clip minimum (an oracle choice), so
    compare with a fixed source (``consensus`` against each raw source) as well.
    """
    raw = {k: v for k, v in scores.items() if k in RAW}
    pack = {k: v for k, v in scores.items() if k in PACK}
    best_raw = min(raw, key=raw.get) if raw else None
    best_pack = min(pack, key=pack.get) if pack else None
    if best_raw is None or best_pack is None:
        return {
            "best_raw": best_raw,
            "best_pack": best_pack,
            "pack_beats_best_raw": False,
            "delta": None,
        }
    delta = round(pack[best_pack] - raw[best_raw], 2)
    return {
        "best_raw": best_raw,
        "best_pack": best_pack,
        "pack_beats_best_raw": delta <= -WIN_MARGIN,
        "delta": delta,
    }
