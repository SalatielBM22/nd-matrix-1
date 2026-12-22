"""Scoring against the DSoundman truth windows: exact and +-1 semitone at 100 ms.

Events are matched one to one to truth notes (``key_truth.match_notes``). An event that matches no
note is a false positive unless its onset lies outside the window or inside an ignore box.
Intervals: Wilson for precision and recall (treats notes as independent, which notes of one chord
are not) and a bootstrap over windows for F1.
"""

from __future__ import annotations

import random
from collections.abc import Iterable, Sequence
from typing import Any

import key_ds
import key_truth

ONSET_TOL_S = 0.1  # ASSUMED: the task's match window (truth onsets are frame times, 33 ms steps)
BOOTSTRAP = 2000  # ASSUMED: resamples of the window set for the F1 interval
CAUSES = ("audio_missed", "video_rejected", "geometry_wrong")


def scored_events(
    window: key_ds.DsWindow, events: Iterable[dict[str, Any]], tolerance: int
) -> tuple[list[dict[str, Any]], list[tuple[int, int]]]:
    """The events that count in ``window`` and their matches ``(truth index, event index)``."""
    t = window.truth
    near = [
        e
        for e in events
        if t.start_s - ONSET_TOL_S <= e["onset_s"] <= t.end_s + ONSET_TOL_S
        and t.midi_lo <= e["midi"] <= t.midi_hi
    ]
    matched = {ei for _ti, ei in key_truth.match_notes(t.notes, near, tolerance, ONSET_TOL_S)}
    kept = [
        e
        for i, e in enumerate(near)
        if i in matched
        or (
            t.start_s <= e["onset_s"] <= t.end_s
            and not any(b.holds(e["midi"], e["onset_s"]) for b in window.ignore)
        )
    ]
    return kept, key_truth.match_notes(t.notes, kept, tolerance, ONSET_TOL_S)


def score_window(
    window: key_ds.DsWindow, events: Iterable[dict[str, Any]], tolerance: int
) -> dict[str, Any]:
    kept, pairs = scored_events(window, events, tolerance)
    return {
        "window": window.id,
        "video": window.video,
        "tp": len(pairs),
        "events": len(kept),
        "truth": len(window.truth.notes),
        "onset_errs": [
            round(kept[ei]["onset_s"] - window.truth.notes[ti].onset_s, 3) for ti, ei in pairs
        ],
    }


def f1(tp: int, events: int, truth: int) -> float:
    return 2 * tp / (events + truth) if events + truth else 0.0


def f1_interval(
    rows: Sequence[dict[str, Any]], n: int = BOOTSTRAP, seed: int = 1
) -> tuple[float, float] | None:
    """2.5 and 97.5 % points of F1 over resamples (with replacement) of the windows."""
    if not rows:
        return None
    rng = random.Random(seed)
    values = []
    for _ in range(n):
        pick = [rows[rng.randrange(len(rows))] for _ in rows]
        values.append(f1(*(sum(r[k] for r in pick) for k in ("tp", "events", "truth"))))
    values.sort()
    return round(values[int(0.025 * n)], 3), round(values[int(0.975 * n) - 1], 3)


def summarize(rows: Sequence[dict[str, Any]]) -> dict[str, Any]:
    """Pooled counts of ``score_window`` rows with ratios and intervals."""
    tp, events, truth = (sum(r[k] for r in rows) for k in ("tp", "events", "truth"))
    errs = sorted(e for r in rows for e in r["onset_errs"])
    return {
        "tp": tp,
        "events": events,
        "truth": truth,
        "precision": round(tp / events, 3) if events else None,
        "precision_ci95": key_truth.wilson_interval(tp, events),
        "recall": round(tp / truth, 3) if truth else None,
        "recall_ci95": key_truth.wilson_interval(tp, truth),
        "f1": round(f1(tp, events, truth), 3),
        "f1_ci95": f1_interval(rows),
        "onset_median_s": errs[len(errs) // 2] if errs else None,
    }


def attribute_misses(
    window: key_ds.DsWindow,
    events: Sequence[dict[str, Any]],
    other: Sequence[dict[str, Any]],
    tolerance: int,
) -> dict[str, int]:
    """Why each truth note has no confirmed event.

    ``events`` are all audio events with a ``confirmed`` flag, ``other`` the same events confirmed
    under the corrected geometry. A missed note with no audio event is ``audio_missed``; one whose
    event was rejected is ``geometry_wrong`` when the corrected geometry confirms that event, else
    ``video_rejected``.
    """
    notes = window.truth.notes
    confirmed = [e for e in events if e["confirmed"]]
    kept, pairs = scored_events(window, confirmed, tolerance)
    hit = {ti for ti, _ei in pairs}
    used = {(kept[ei]["midi"], kept[ei]["onset_s"]) for _ti, ei in pairs}
    rest = [e for e in events if (e["midi"], e["onset_s"]) not in used]
    missed = [(ti, n) for ti, n in enumerate(notes) if ti not in hit]
    pairs2 = key_truth.match_notes([n for _ti, n in missed], rest, tolerance, ONSET_TOL_S)
    fixed = {(e["midi"], e["onset_s"]) for e in other if e["confirmed"]}
    out = {"hit": len(hit), **dict.fromkeys(CAUSES, 0)}
    for _mi, ei in pairs2:
        key = (rest[ei]["midi"], rest[ei]["onset_s"])
        out["geometry_wrong" if key in fixed else "video_rejected"] += 1
    out["audio_missed"] = len(missed) - len(pairs2)
    return out
