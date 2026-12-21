"""Video support of an audio note event from per-frame key evidence.

``onset_support`` is the shipped rule moved onto timestamps: the fraction of frames inside a window
around the audio onset in which a fingertip is within ``tolerance`` semitones of the note. With
``pad_s`` = 0.3 s and 30 fps it is the "high-rate sampling around the onset" variant; the shipped
detector (``video_ref.video_support``) averages 4 fps frames over onset - 0.3 s .. offset + 0.3 s.
"""

from __future__ import annotations

from collections.abc import Sequence

import audio_notes


def frames_in_window(times: Sequence[float], lo: float, hi: float) -> list[int]:
    """Indices of frames with ``lo <= t <= hi`` (``times`` ascending)."""
    return [i for i, t in enumerate(times) if lo <= t <= hi]


def onset_support(
    events: Sequence[audio_notes.NoteEvent],
    times: Sequence[float],
    candidates: Sequence[set[int]],
    pad_s: float = 0.3,
    tolerance: int = 1,
) -> list[float]:
    """Fraction of frames in ``[onset - pad_s, onset + pad_s]`` with a fingertip near the note."""
    out: list[float] = []
    for e in events:
        idx = frames_in_window(times, e.onset_s - pad_s, e.onset_s + pad_s)
        if not idx:
            out.append(0.0)
            continue
        hits = sum(1 for i in idx if any(abs(m - e.midi) <= tolerance for m in candidates[i]))
        out.append(hits / len(idx))
    return out


def wanted_times(
    events: Sequence[audio_notes.NoteEvent], times: Sequence[float], pad_s: float
) -> set[int]:
    """Frame indices needed by ``onset_support`` (to skip the rest of the clip)."""
    need: set[int] = set()
    for e in events:
        need.update(frames_in_window(times, e.onset_s - pad_s, e.onset_s + pad_s))
    return need
