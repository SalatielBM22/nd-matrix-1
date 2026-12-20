#!/usr/bin/env python3
"""Interval coverage of reference notes by a transcribed note list.

Onset F1 punishes a transcriber that joins repeated organ notes into one long key. Coverage asks
instead: is each reference note sounding, as the same key, for at least ``MIN_FRACTION`` of its
length? ``mode`` is ``exact`` (same MIDI number), ``pitch_class`` (any octave) or ``any`` (time
only), so a wrong octave and a wrong key are told apart.
"""

from __future__ import annotations

from typing import Any, Sequence

MIN_FRACTION = 0.5  # ASSUMED: a note counts as found when half of it is covered
MODES = ("exact", "pitch_class", "any")


def _same(mode: str, est_midi: int, ref_midi: int) -> bool:
    if mode == "exact":
        return est_midi == ref_midi
    if mode == "pitch_class":
        return (est_midi - ref_midi) % 12 == 0
    if mode == "any":
        return True
    raise ValueError(f"unknown mode {mode!r} (exact, pitch_class, any)")


def coverage(
    ref: Sequence[dict[str, Any]],
    est: Sequence[dict[str, Any]],
    mode: str = "exact",
    min_fraction: float = MIN_FRACTION,
) -> dict[str, float]:
    """``{"covered", "n_ref", "fraction"}``: reference notes found by one ``est`` note."""
    covered = 0
    for r in ref:
        length = r["offset_s"] - r["onset_s"]
        best = max(
            (
                min(e["offset_s"], r["offset_s"]) - max(e["onset_s"], r["onset_s"])
                for e in est
                if _same(mode, e["midi"], r["midi"])
            ),
            default=0.0,
        )
        covered += best >= min_fraction * length
    return {
        "covered": covered,
        "n_ref": len(ref),
        "fraction": round(covered / len(ref), 3) if ref else 0.0,
    }
