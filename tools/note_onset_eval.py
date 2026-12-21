#!/usr/bin/env python3
"""Onset-F1 scoring, union and intersection of note lists against video-confirmed notes.

``tools/transcribe_agree.py`` counts exact-key onset matches at one tolerance. This module adds
the usual onset F1 (50 and 100 ms, with and without the pitch), the pitch-class and time-only
variants through ``note_coverage``, and the union / intersection of two note sources.

All note lists share one time base (clip seconds). The reference is the video-confirmed set: the
detector's selection of keys a fingertip was near, **not** every key played, so precision is a
lower bound and every score bounds agreement, it is not accuracy (``piano-transcription.md`` s5).
"""

from __future__ import annotations

import random
from typing import Any, Mapping, Sequence

import note_coverage

# ASSUMED: 50 ms is the common MIR onset window, 100 ms a loose one for the late onsets of a
# transcriber (Transkun is 23 to 46 ms late on these clips, synth-transcription-muscriptor.md);
# 150 ms is the window of that note, kept so its committed MuScriptor rows can be compared.
TOLERANCES_S = (0.05, 0.10, 0.15)


def match_count(
    truth: Sequence[Mapping[str, Any]],
    est: Sequence[Mapping[str, Any]],
    tol_s: float,
    pitch: bool = True,
) -> int:
    """One-to-one onset matches, closest pairs first (same MIDI number when ``pitch``)."""
    return sum(matched_flags(truth, est, tol_s, pitch))


def prf(
    truth: Sequence[Mapping[str, Any]],
    est: Sequence[Mapping[str, Any]],
    tol_s: float,
    pitch: bool = True,
) -> dict[str, float]:
    """Recall, precision (a lower bound against confirmed notes) and F1 of one tolerance."""
    tp = match_count(truth, est, tol_s, pitch)
    rec = tp / len(truth) if truth else 0.0
    pre = tp / len(est) if est else 0.0
    f1 = 2 * rec * pre / (rec + pre) if rec + pre else 0.0
    return {"tp": tp, "recall": round(rec, 3), "precision": round(pre, 3), "f1": round(f1, 3)}


def score(truth: Sequence[Mapping[str, Any]], est: Sequence[Mapping[str, Any]]) -> dict[str, Any]:
    """Every metric of one source against one reference set."""
    out: dict[str, Any] = {"n_truth": len(truth), "n_est": len(est)}
    for tol in TOLERANCES_S:
        ms = int(round(tol * 1000))
        out[f"pitch_{ms}ms"] = prf(truth, est, tol, True)
        out[f"nopitch_{ms}ms"] = prf(truth, est, tol, False)
    for mode in note_coverage.MODES:
        out[f"cover_{mode}"] = note_coverage.coverage(truth, est, mode)["fraction"]
    return out


def intersection(
    a: Sequence[dict[str, Any]], b: Sequence[Mapping[str, Any]], tol_s: float
) -> list[dict[str, Any]]:
    """Notes of ``a`` that ``b`` also has (same key, onsets within ``tol_s``, one-to-one)."""
    pairs = sorted(
        (abs(x["onset_s"] - y["onset_s"]), i, j)
        for i, x in enumerate(a)
        for j, y in enumerate(b)
        if x["midi"] == y["midi"] and abs(x["onset_s"] - y["onset_s"]) <= tol_s
    )
    used_a: set[int] = set()
    used_b: set[int] = set()
    for _, i, j in pairs:
        if i not in used_a and j not in used_b:
            used_a.add(i)
            used_b.add(j)
    return [x for i, x in enumerate(a) if i in used_a]


def union(
    a: Sequence[dict[str, Any]], b: Sequence[dict[str, Any]], tol_s: float
) -> list[dict[str, Any]]:
    """Notes of ``a`` plus the notes of ``b`` that ``a`` does not have (no double counting)."""
    shared = intersection(b, a, tol_s)
    ids = {id(x) for x in shared}
    return sorted(
        [*a, *(y for y in b if id(y) not in ids)], key=lambda e: (e["onset_s"], e["midi"])
    )


def window(
    events: Sequence[Mapping[str, Any]], at_s: float, duration_s: float
) -> list[dict[str, Any]]:
    """Notes starting inside ``[at_s, at_s + duration_s)``, re-based to clip time."""
    return [
        {**e, "onset_s": e["onset_s"] - at_s, "offset_s": e["offset_s"] - at_s}
        for e in events
        if at_s <= e["onset_s"] < at_s + duration_s
    ]


def matched_flags(
    truth: Sequence[Mapping[str, Any]],
    est: Sequence[Mapping[str, Any]],
    tol_s: float,
    pitch: bool = True,
) -> list[bool]:
    """Per reference note: found by an ``est`` note (one-to-one, same rule as ``match_count``)."""
    pairs = sorted(
        (abs(e["onset_s"] - t["onset_s"]), i, j)
        for i, t in enumerate(truth)
        for j, e in enumerate(est)
        if abs(e["onset_s"] - t["onset_s"]) <= tol_s and (not pitch or e["midi"] == t["midi"])
    )
    used_t: set[int] = set()
    used_e: set[int] = set()
    for _, i, j in pairs:
        if i not in used_t and j not in used_e:
            used_t.add(i)
            used_e.add(j)
    return [i in used_t for i in range(len(truth))]


def paired_recall_bootstrap(
    flags_a: Sequence[bool], flags_b: Sequence[bool], n_boot: int = 10000, seed: int = 0
) -> dict[str, float]:
    """Mean recall difference A minus B over reference notes, with a 95 % percentile interval.

    Resamples the reference notes, so it measures the sampling noise of the note list of one clip.
    Notes of one clip are not independent (repeated keys, one pass of one hand), so the interval is
    optimistic: read it as a floor, never as a significance level.
    """
    if len(flags_a) != len(flags_b) or not flags_a:
        raise ValueError("need two equal-length, non-empty flag lists")
    d = [int(a) - int(b) for a, b in zip(flags_a, flags_b)]
    rng = random.Random(seed)
    n = len(d)
    means = sorted(sum(rng.choices(d, k=n)) / n for _ in range(n_boot))
    return {
        "mean": round(sum(d) / n, 3),
        "lo": round(means[int(0.025 * (n_boot - 1))], 3),
        "hi": round(means[int(0.975 * (n_boot - 1))], 3),
    }
