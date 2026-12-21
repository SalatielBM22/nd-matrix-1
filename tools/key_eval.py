#!/usr/bin/env python3
"""Measure the video note detector on the hand-labelled truth windows.

    uv run python -I tools/key_eval.py baseline          # shipped detector: 4 fps, default geometry
    uv run python -I tools/key_eval.py baseline_geo      # same, with the per-video geometry

Each variant turns the audio events of a window's clip into ``confirmed`` / not confirmed and is
scored by ``key_truth.score_window``. Clips are read from the git-ignored ``.reference/`` folder
(main checkout or ``NS4_REFERENCE_DIR``); audio events are cached there as derived JSON.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from collections.abc import Callable, Sequence
from dataclasses import replace
from functools import partial
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))  # `python -I` drops the script dir

import audio_notes  # noqa: E402
import key_calibrate  # noqa: E402
import key_frames  # noqa: E402
import key_gaplines  # noqa: E402
import key_hands  # noqa: E402
import key_press  # noqa: E402
import key_support  # noqa: E402
import key_truth  # noqa: E402
import key_vision  # noqa: E402
import numpy as np  # noqa: E402
import video_ref  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
CACHE_NAME = "key_cache"
COMMITTED = ROOT / "docs" / "research" / "data"  # derived audio events and fingertip landmarks
Variant = Callable[["WindowContext"], list[dict[str, Any]]]


def reference_dirs() -> list[Path]:
    """``.reference`` of this checkout, the main checkout (worktrees) and ``NS4_REFERENCE_DIR``."""
    dirs = [Path(p) for p in os.environ.get("NS4_REFERENCE_DIR", "").split(os.pathsep) if p]
    dirs.append(ROOT / ".reference")
    for parent in ROOT.parents:
        if (parent / ".git").is_dir():
            dirs.append(parent / ".reference")
            break
    return [d for d in dirs if d.is_dir()]


def _streams(path: Path) -> set[str]:
    out = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
            str(path),
        ],
        capture_output=True,
        text=True,
    ).stdout
    return set(out.split())


def locate_media(video_id: str, dirs: Sequence[Path] | None = None) -> Path:
    """A local file with video and audio streams whose name holds ``video_id``."""
    for d in dirs if dirs is not None else reference_dirs():
        files = sorted(
            (
                p
                for p in d.rglob(f"*{video_id}*")
                if p.suffix.lower() in video_ref.VIDEO_EXTENSIONS and p.is_file()
            ),
            key=lambda p: -p.stat().st_size,
        )
        for p in files:
            if {"video", "audio"} <= _streams(p):
                return p
    raise FileNotFoundError(f"no local media with audio and video for {video_id}")


class WindowContext:
    """One truth window with its clip, geometry and cached audio events."""

    def __init__(self, window: key_truth.TruthWindow, media: Path | None = None):
        self.window = window
        try:
            self.media: Path | None = media or locate_media(window.video)
        except FileNotFoundError:
            self.media = None  # rescoring from the committed derived data needs no clip
        self.clip_start, self.clip_duration = window.clip()
        self.geometry = key_vision.GEOMETRIES[window.geometry]
        self._events: list[audio_notes.NoteEvent] | None = None
        self.calibration: key_calibrate.Calibration | None = None
        self.gap_lines: key_gaplines.GapLines | None = None

    def with_auto(self, sample_fps: float = 2.0) -> WindowContext:
        """Replace the preset geometry by one calibrated on this clip (preset when it fails)."""
        g = self.geometry
        frames = [
            f for _t, f in key_frames.iter_frames(
                self.media, self.clip_start, self.clip_duration, sample_fps, g.crop
            )
        ]  # fmt: skip
        model = "compact73" if g.name.startswith("compact") else "ha88"
        cal = key_calibrate.calibrate(key_calibrate.reference_luma(frames), model, g.crop, "auto")
        self.calibration = cal
        if cal is not None:
            self.geometry = cal.geometry
        return self

    def with_gap_lines(self, sample_fps: float = 2.0) -> WindowContext:
        """``with_auto`` plus a line per white-key boundary (affine calibration when it fails)."""
        if self.media is None:
            raise FileNotFoundError(f"{self.window.id}: the gap line fit needs the clip")
        self.with_auto(sample_fps)
        if self.calibration is None:
            return self
        frames = key_frames.iter_frames(
            self.media, self.clip_start, self.clip_duration, sample_fps, self.geometry.crop
        )
        ref = key_calibrate.reference_luma([f for _t, f in frames])
        band = key_calibrate.black_band(ref)
        h, w = ref.shape
        rows = key_calibrate.front_rows(band, h, 0.08, 0.88)
        g = self.geometry
        self.gap_lines = key_gaplines.fit_gap_lines(ref, rows, g.c_left * w, g.wk * w)
        if self.gap_lines is not None:
            self.geometry = replace(g, front_affine=(1.0, 0.0), front_warp=None)
        return self

    def cache_path(self) -> Path:
        for parent in self.media.parents if self.media else ():
            if parent.name == ".reference":
                return parent / CACHE_NAME / f"{self.window.id}_audio.json"
        return ROOT / ".reference" / CACHE_NAME / f"{self.window.id}_audio.json"

    def audio_events(self) -> list[audio_notes.NoteEvent]:
        if self._events is not None:
            return self._events
        for cache in (self.cache_path(), COMMITTED / "key_audio" / f"{self.window.id}_audio.json"):
            if cache.is_file():
                raw = json.loads(cache.read_text(encoding="utf-8"))
                self._events = [audio_notes.NoteEvent(**e) for e in raw]
                return self._events
        if self.media is None:
            raise FileNotFoundError(f"no audio events or clip for {self.window.video}")
        cache = self.cache_path()
        with tempfile.TemporaryDirectory() as tmp:
            wav = Path(tmp) / "clip.wav"
            subprocess.run(
                [
                    "ffmpeg", "-v", "error", "-y", "-ss", f"{self.clip_start:.3f}",
                    "-t", f"{self.clip_duration:.3f}", "-i", str(self.media), "-vn", "-ac", "2",
                    "-ar", "48000", "-c:a", "pcm_f32le", str(wav),
                ],
                check=True,
            )  # fmt: skip
            sr, left, right = video_ref.read_wav_stereo(wav)
        mono = 0.5 * (np.asarray(left) + np.asarray(right))
        events = audio_notes.transcribe(mono, sr)
        # event times are clip-relative; shift to video time
        self._events = [
            audio_notes.NoteEvent(e.midi, e.onset_s + self.clip_start, e.offset_s + self.clip_start,
                                  e.strength)
            for e in events
        ]  # fmt: skip
        cache.parent.mkdir(parents=True, exist_ok=True)
        cache.write_text(
            json.dumps([e.to_dict() for e in self._events]), encoding="utf-8"
        )  # NoteEvent.to_dict rounds to 3 decimals
        return self._events


def _as_event_dicts(
    events: Sequence[audio_notes.NoteEvent], support: Sequence[float], threshold: float
) -> list[dict[str, Any]]:
    return [
        {**e.to_dict(), "video_support": round(s, 3), "confirmed": s >= threshold}
        for e, s in zip(events, support, strict=True)
    ]


def fingertip_frames(
    ctx: WindowContext, fps: float, legacy: bool, only: set[int] | None = None
) -> tuple[float, list[set[int]]]:
    """Fingertip candidate MIDI set per frame; ``legacy`` = shipped crop and key table.

    With ``only`` (frame indices) the other frames are skipped (empty sets).
    """
    if legacy:
        crop, keys = key_vision.DEFAULT_KEYBOARD_CROP, key_vision.build_keys()
        bb, ps = key_vision.BLACK_KEY_BOTTOM, key_vision.PANEL_STRIP
        unwarp = None
    else:
        g = ctx.geometry
        crop, keys, bb, ps = g.crop, key_vision.build_keys_geo(g), g.black_bottom, g.panel_strip
        unwarp = None if g.front_warp is None else partial(key_vision.unwarp_x, g)
    frames = key_frames.iter_frames(ctx.media, ctx.clip_start, ctx.clip_duration, fps, crop)
    cands = [
        key_vision.candidate_keys(rgb, keys, bb, ps, unwarp) if only is None or i in only else set()
        for i, (_t, rgb) in enumerate(frames)
    ]
    return ctx.clip_start, cands


def _support(ctx: WindowContext, cands: list[set[int]], fps: float, t0: float) -> list[float]:
    """``video_ref.video_support`` on clip-relative times (frames are indexed from the clip)."""
    rel = [
        audio_notes.NoteEvent(e.midi, e.onset_s - t0, e.offset_s - t0, e.strength)
        for e in ctx.audio_events()
    ]
    return video_ref.video_support(rel, cands, fps=fps)


def variant_baseline(ctx: WindowContext, legacy: bool = True) -> list[dict[str, Any]]:
    """The shipped detector: 4 fps over the whole clip, +-1 semitone, support >= 0.30."""
    t0, cands = fingertip_frames(ctx, video_ref.KEY_FRAME_FPS, legacy)
    support = _support(ctx, cands, video_ref.KEY_FRAME_FPS, t0)
    return _as_event_dicts(ctx.audio_events(), support, video_ref.VIDEO_SUPPORT_MIN)


ONSET_FPS = 30.0
ONSET_PAD_S = 0.3


def variant_onset(
    ctx: WindowContext, legacy: bool, fps: float = ONSET_FPS, pad_s: float = ONSET_PAD_S
) -> list[dict[str, Any]]:
    """Fingertips sampled at ``fps`` only in ``onset +- pad_s`` of each audio event."""
    events = ctx.audio_events()
    n = int(ctx.clip_duration * fps) + 1
    times = [ctx.clip_start + i / fps for i in range(n)]
    need = key_support.wanted_times(events, times, pad_s)
    _t0, cands = fingertip_frames(ctx, fps, legacy, only=need)
    times = times[: len(cands)]  # the decoder may return fewer frames at the end of the clip
    support = key_support.onset_support(events, times, cands, pad_s, tolerance=1)
    return _as_event_dicts(events, support, video_ref.VIDEO_SUPPORT_MIN)


PRESS_TAU = 1.0  # ASSUMED: luminance units (0..255) the key must darken after the onset


def variant_press(
    ctx: WindowContext, tau: float = PRESS_TAU, fps: float = ONSET_FPS
) -> list[dict[str, Any]]:
    """Onset-window fingertip support AND the audio pitch's key darkens after the onset."""
    events = ctx.audio_events()
    g = ctx.geometry
    keys = key_vision.build_keys_geo(g)
    times: list[float] = []
    lums: list[np.ndarray] = []
    frees: list[np.ndarray] = []
    cands: list[set[int]] = []
    regions = None
    for t, rgb in key_frames.iter_frames(ctx.media, ctx.clip_start, ctx.clip_duration, fps, g.crop):
        if regions is None:
            h, w = rgb.shape[:2]
            regions = key_press.key_regions(keys, h, w, g.black_bottom, g.panel_strip)
        skin = key_vision.skin_mask(rgb, g.panel_strip)
        lum, free = key_press.key_features(rgb, regions, skin)
        times.append(t)
        lums.append(lum)
        frees.append(free)
        cands.append(key_vision.candidate_keys(rgb, keys, g.black_bottom, g.panel_strip))
    support = key_support.onset_support(events, times, cands, ONSET_PAD_S, tolerance=1)
    order = list(regions or {})
    lum_a, free_a = np.array(lums), np.array(frees)
    out = _as_event_dicts(events, support, video_ref.VIDEO_SUPPORT_MIN)
    for e, row in zip(events, out, strict=True):
        delta = None
        if e.midi in order:
            i = order.index(e.midi)
            delta = key_press.press_delta(times, lum_a[:, i], free_a[:, i], e.onset_s)
        row["press_delta"] = None if delta is None else round(delta, 2)
        row["confirmed"] = bool(row["confirmed"] and delta is not None and delta <= -tau)
    return out


def variant_hands(ctx: WindowContext) -> list[dict[str, Any]]:
    """Onset-window support with MediaPipe fingertips read from ``key_hands.py dump`` output."""
    name = f"{ctx.window.id}_hands.json"
    found = [
        p for p in (ctx.cache_path().with_name(name), COMMITTED / "key_hands" / name) if p.is_file()
    ]
    if not found:
        raise FileNotFoundError(
            f"{name}: run key_hands.py dump {ctx.window.id} in the mediapipe venv"
        )
    data = json.loads(found[0].read_text(encoding="utf-8"))
    unwarp = None
    if ctx.gap_lines is not None:
        unwarp = partial(key_gaplines.unwarp_lines, ctx.gap_lines)
    times, cands = key_hands.dump_candidates(data, ctx.geometry, unwarp)
    events = ctx.audio_events()
    support = key_support.onset_support(events, times, cands, ONSET_PAD_S, tolerance=1)
    return _as_event_dicts(events, support, video_ref.VIDEO_SUPPORT_MIN)


VARIANTS: dict[str, Variant] = {
    "hands30_geo": variant_hands,
    "hands30_auto": lambda ctx: variant_hands(ctx.with_auto()),
    "hands30_lines": lambda ctx: variant_hands(ctx.with_gap_lines()),
    "baseline_auto": lambda ctx: variant_baseline(ctx.with_auto(), legacy=False),
    "onset30_auto": lambda ctx: variant_onset(ctx.with_auto(), legacy=False),
    "press30_geo": variant_press,
    "baseline": variant_baseline,
    "baseline_geo": lambda ctx: variant_baseline(ctx, legacy=False),
    "onset30": lambda ctx: variant_onset(ctx, legacy=True),
    "onset30_geo": lambda ctx: variant_onset(ctx, legacy=False),
}


def run_variant(
    name: str, windows: Sequence[key_truth.TruthWindow]
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    per: list[dict[str, Any]] = []
    for w in windows:
        ctx = WindowContext(w)
        events = VARIANTS[name](ctx)
        entry = key_truth.score_window(w, events)
        entry["events"] = [
            {k: e[k] for k in ("midi", "onset_s", "video_support", "confirmed")}
            for e in key_truth.events_in_window(w, events)
        ]
        per.append(entry)
    return key_truth.aggregate(per), per


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("variant", choices=sorted(VARIANTS))
    ap.add_argument("--truth", type=Path, default=key_truth.DEFAULT_TRUTH)
    ap.add_argument("--windows", nargs="*", help="window ids (default: all)")
    ap.add_argument("--json", type=Path, help="write the aggregate and per-window result here")
    args = ap.parse_args(argv)
    windows = [
        w for w in key_truth.load_truth(args.truth) if not args.windows or w.id in args.windows
    ]
    agg, per = run_variant(args.variant, windows)
    print(key_truth.format_report(args.variant, agg))
    if args.json:
        args.json.write_text(
            json.dumps({"variant": args.variant, "aggregate": agg, "windows": per}, indent=1),
            encoding="utf-8",
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
