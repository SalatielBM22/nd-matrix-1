"""Hand-labelled truth windows and scoring for the video note detector.

A truth file (``docs/research/data/key_truth.json``) lists windows of hardware-video clips in
which every note inside a MIDI range was read by frame inspection. ``score_window`` compares the
events of a detector (audio events with a ``confirmed`` flag, see ``video_ref.detect_played_notes``)
against one window and reports precision, recall and onset error at 0 and +-1 semitone, for all
audio events and for the confirmed ones only.

Only derived numbers live in the truth file (MIDI, seconds); no frame or video is stored.
"""

from __future__ import annotations

import json
import statistics
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

DEFAULT_TRUTH = (
    Path(__file__).resolve().parents[1] / "docs" / "research" / "data" / "key_truth.json"
)
ONSET_TOL_S = 0.25  # EMPIRICAL: truth onsets are read at 5 fps (0.2 s steps), so +-0.25 s matches
TOLERANCES = (0, 1)


@dataclass(frozen=True)
class TruthNote:
    midi: int
    onset_s: float
    confidence: str = "medium"  # high: finger and key clearly seen, medium: finger within +-1 key


@dataclass(frozen=True)
class TruthWindow:
    id: str
    video: str
    start_s: float
    end_s: float
    midi_lo: int
    midi_hi: int
    geometry: str  # key into key_geometry presets: "compact73_overhead", "ha88_overhead"
    notes: tuple[TruthNote, ...]

    def clip(self, pad_s: float = 0.5) -> tuple[float, float]:
        """(start_s, duration_s) of the clip handed to the detector (window plus padding)."""
        start = max(0.0, self.start_s - pad_s)
        return start, self.end_s + pad_s - start


def load_truth(path: Path = DEFAULT_TRUTH) -> list[TruthWindow]:
    raw = json.loads(Path(path).read_text(encoding="utf-8"))
    out: list[TruthWindow] = []
    for w in raw["windows"]:
        notes = tuple(
            TruthNote(int(n["midi"]), float(n["onset_s"]), n.get("confidence", "medium"))
            for n in sorted(w["notes"], key=lambda n: n["onset_s"])
        )
        out.append(
            TruthWindow(
                id=w["id"],
                video=w["video"],
                start_s=float(w["start_s"]),
                end_s=float(w["end_s"]),
                midi_lo=int(w["midi_range"][0]),
                midi_hi=int(w["midi_range"][1]),
                geometry=w["geometry"],
                notes=notes,
            )
        )
    return out


def events_in_window(window: TruthWindow, events: Iterable[dict[str, Any]]) -> list[dict[str, Any]]:
    """Detector events whose onset and pitch fall inside the labelled window."""
    return [
        e
        for e in events
        if window.start_s - 0.05 <= e["onset_s"] <= window.end_s
        and window.midi_lo <= e["midi"] <= window.midi_hi
    ]


def match_notes(
    truth: Sequence[TruthNote],
    events: Sequence[dict[str, Any]],
    tolerance: int,
    onset_tol_s: float = ONSET_TOL_S,
) -> list[tuple[int, int]]:
    """One-to-one greedy matching (smallest onset gap first) of truth notes to events."""
    pairs = sorted(
        (abs(e["onset_s"] - t.onset_s), abs(e["midi"] - t.midi), ti, ei)
        for ti, t in enumerate(truth)
        for ei, e in enumerate(events)
        if abs(e["midi"] - t.midi) <= tolerance and abs(e["onset_s"] - t.onset_s) <= onset_tol_s
    )
    used_t: set[int] = set()
    used_e: set[int] = set()
    out: list[tuple[int, int]] = []
    for _dt, _dm, ti, ei in pairs:
        if ti in used_t or ei in used_e:
            continue
        used_t.add(ti)
        used_e.add(ei)
        out.append((ti, ei))
    return out


def _counts(
    truth: Sequence[TruthNote], events: Sequence[dict[str, Any]], tolerance: int
) -> dict[str, Any]:
    pairs = match_notes(truth, events, tolerance)
    errs = [events[ei]["onset_s"] - truth[ti].onset_s for ti, ei in pairs]
    return {"events": len(events), "tp": len(pairs), "truth": len(truth), "onset_errs": errs}


def score_window(
    window: TruthWindow, events: Iterable[dict[str, Any]], tolerances: Sequence[int] = TOLERANCES
) -> dict[str, Any]:
    """Raw counts per tolerance for all events (``audio``) and confirmed ones (``confirmed``)."""
    inside = events_in_window(window, events)
    confirmed = [e for e in inside if e.get("confirmed")]
    out: dict[str, Any] = {"window": window.id, "n_truth": len(window.notes)}
    for tol in tolerances:
        out[f"audio_tol{tol}"] = _counts(window.notes, inside, tol)
        out[f"confirmed_tol{tol}"] = _counts(window.notes, confirmed, tol)
    return out


def wilson_interval(k: int, n: int, z: float = 1.96) -> tuple[float, float] | None:
    """Wilson 95 % interval of a proportion ``k / n`` (``None`` for n = 0)."""
    if n == 0:
        return None
    p = k / n
    denom = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / denom
    half = z * ((p * (1 - p) / n + z * z / (4 * n * n)) ** 0.5) / denom
    return round(max(0.0, centre - half), 3), round(min(1.0, centre + half), 3)


def _ratio(a: float, b: float) -> float | None:
    return round(a / b, 3) if b else None


def aggregate(per_window: Sequence[dict[str, Any]], tolerances: Sequence[int] = TOLERANCES) -> dict:
    """Precision, recall and onset error summed over windows."""
    out: dict[str, Any] = {
        "windows": len(per_window),
        "n_truth": sum(w["n_truth"] for w in per_window),
    }
    for kind in ("audio", "confirmed"):
        for tol in tolerances:
            key = f"{kind}_tol{tol}"
            events = sum(w[key]["events"] for w in per_window)
            tp = sum(w[key]["tp"] for w in per_window)
            truth = sum(w[key]["truth"] for w in per_window)
            errs = [abs(x) for w in per_window for x in w[key]["onset_errs"]]
            out[key] = {
                "events": events,
                "tp": tp,
                "precision_ci95": wilson_interval(tp, events),
                "recall_ci95": wilson_interval(tp, truth),
                "precision": _ratio(tp, events),
                "recall": _ratio(tp, truth),
                "onset_mae_s": round(statistics.fmean(errs), 3) if errs else None,
            }
    for tol in tolerances:
        a, c = out[f"audio_tol{tol}"], out[f"confirmed_tol{tol}"]
        # share of true audio events kept, and of false audio events rejected, by the video check
        out[f"retention_tol{tol}"] = _ratio(c["tp"], a["tp"])
        out[f"rejection_tol{tol}"] = _ratio(
            (a["events"] - a["tp"]) - (c["events"] - c["tp"]), a["events"] - a["tp"]
        )
    return out


def format_report(title: str, agg: dict[str, Any]) -> str:
    """One compact text table of an ``aggregate`` result."""
    lines = [f"{title}: {agg['windows']} windows, {agg['n_truth']} truth notes"]
    lines.append("  set        tol  events  tp  precision  recall  onset_mae_s")
    for kind in ("audio", "confirmed"):
        for tol in TOLERANCES:
            r = agg[f"{kind}_tol{tol}"]
            lines.append(
                f"  {kind:<10} {tol:>3}  {r['events']:>6} {r['tp']:>3}  {r['precision']!s:>9}"
                f"  {r['recall']!s:>6}  {r['onset_mae_s']!s:>11}"
            )
    for tol in TOLERANCES:
        lines.append(
            f"  video check tol {tol}: keeps {agg[f'retention_tol{tol}']} of true audio events, "
            f"rejects {agg[f'rejection_tol{tol}']} of false ones"
        )
    return "\n".join(lines)
