"""Audio x video confirmation rules for the key-state detector (opt-in evaluation only).

``Config()`` (``DEFAULT``) is the onset-window rule of ``key_eval.py`` variants ``onset30`` and
``hands30``: flat weights, +-1 semitone, onset +-0.3 s, support >= 0.30. The other fields are the
confidence-weighted variants compared under leave-one-window-out by ``key_lowo.py``. Nothing here
changes ``video_ref.py``.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

import audio_notes
import key_support
import video_ref

ONSET_PAD_S = 0.3  # EMPIRICAL: same window as key_eval.ONSET_PAD_S (video-key-detector.md s2)


@dataclass(frozen=True)
class Config:
    """One confirmation rule."""

    pad_s: float = ONSET_PAD_S
    neighbor: float = 1.0  # weight of a fingertip one semitone off (exact hit = 1)
    taper: bool = False  # triangular frame weight, 1 at the onset and 0 at onset +- pad_s
    audio_weight: float = 0.0  # score = (1 - w) * video + w * strength rank
    product: bool = False  # score = video * strength rank (audio_weight unused)
    threshold: float = video_ref.VIDEO_SUPPORT_MIN


DEFAULT = Config()


def weighted_support(
    events: Sequence[audio_notes.NoteEvent],
    times: Sequence[float],
    candidates: Sequence[set[int]],
    pad_s: float,
    neighbor: float,
    taper: bool,
) -> list[float]:
    """``key_support.onset_support`` with a weight per hit distance and per frame time."""
    out: list[float] = []
    for e in events:
        num = den = 0.0
        for i in key_support.frames_in_window(times, e.onset_s - pad_s, e.onset_s + pad_s):
            w = max(0.0, 1.0 - abs(times[i] - e.onset_s) / pad_s) if taper else 1.0
            if e.midi in candidates[i]:
                hit = 1.0
            elif e.midi - 1 in candidates[i] or e.midi + 1 in candidates[i]:
                hit = neighbor
            else:
                hit = 0.0
            num += w * hit
            den += w
        out.append(num / den if den else 0.0)
    return out


def strength_rank(events: Sequence[audio_notes.NoteEvent]) -> list[float]:
    """Share of the clip's events that are not stronger than each event (uses no labels)."""
    return [sum(o.strength <= e.strength for o in events) / len(events) for e in events]


def confirm(config: Config, video: Sequence[float], audio: Sequence[float]) -> list[bool]:
    w = config.audio_weight
    scores = [
        v * a if config.product else (1.0 - w) * v + w * a
        for v, a in zip(video, audio, strict=True)
    ]
    return [s >= config.threshold for s in scores]
