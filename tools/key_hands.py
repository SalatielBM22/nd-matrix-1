#!/usr/bin/env python3
"""Hand-landmark fingertips (MediaPipe Hands) as an opt-in replacement for the RGB skin mask.

MediaPipe is an optional dependency that is never imported at module load: it lives in an isolated
venv (``.reference/mediapipe-trial/venv``), outside the project dependencies. Two halves:

* ``dump`` (run inside that venv) decodes a truth window with ``key_frames`` and writes the 21
  landmarks of every detected hand per frame as derived numbers (JSON, full-frame fractions);
* ``fingertip_candidates`` / ``frame_candidates`` (pure numpy, tested on synthetic landmarks) turn
  those numbers into the MIDI candidate set per frame used by ``key_eval.py`` (variant
  ``hands30_geo``).

    .reference/mediapipe-trial/venv/Scripts/python.exe -I tools/key_hands.py dump <window-id>
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Callable, Sequence
from functools import partial
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))  # `python -I` drops the script dir

import key_vision  # noqa: E402,F401  (only numpy at import time)

FINGERTIPS = (4, 8, 12, 16, 20)  # thumb, index, middle, ring, pinky tip landmark indices
DUMP_CROP_Y0 = 0.55  # the model sees the lower part of the frame so whole hands are in view
MODEL_NAME = "hand_landmarker.task"
INSTALL_HINT = (
    "mediapipe is optional and not installed here. Create the isolated venv: "
    "uv venv --python 3.12 .reference/mediapipe-trial/venv && "
    "uv pip install --python .reference/mediapipe-trial/venv/Scripts/python.exe mediapipe==1.5.0"
)


def import_mediapipe() -> Any:
    """Import mediapipe lazily with a clear message when it is missing."""
    try:
        import mediapipe  # noqa: PLC0415
    except ImportError as exc:  # pragma: no cover - exercised through monkeypatching in tests
        raise ImportError(INSTALL_HINT) from exc
    return mediapipe


def tips_in_crop(
    landmarks: Sequence[Sequence[float]],
    frame_crop: tuple[float, float, float, float],
    keys_crop: tuple[float, float, float, float],
) -> list[tuple[float, float]]:
    """Fingertips of one hand as (x, y) fractions of the keyboard crop ``keys_crop``.

    ``landmarks`` are 21 (x, y) pairs as fractions of the decoded crop ``frame_crop``; both crops
    are (x0, y0, x1, y1) fractions of the full frame. Points outside the keyboard crop are dropped.
    """
    fx0, fy0, fx1, fy1 = frame_crop
    kx0, ky0, kx1, ky1 = keys_crop
    out: list[tuple[float, float]] = []
    for i in FINGERTIPS:
        x_full = fx0 + landmarks[i][0] * (fx1 - fx0)
        y_full = fy0 + landmarks[i][1] * (fy1 - fy0)
        x = (x_full - kx0) / (kx1 - kx0)
        y = (y_full - ky0) / (ky1 - ky0)
        if 0.0 <= x <= 1.0 and 0.0 <= y <= 1.0:
            out.append((x, y))
    return out


def frame_candidates(
    hands: Sequence[Sequence[Sequence[float]]],
    frame_crop: tuple[float, float, float, float],
    keys_crop: tuple[float, float, float, float],
    keys: list[key_vision.Key],
    black_bottom: float,
    unwarp: Callable[[float, float], float] | None = None,
) -> set[int]:
    """MIDI keys under the fingertips of all hands in one frame."""
    out: set[int] = set()
    for lm in hands:
        for x, y in tips_in_crop(lm, frame_crop, keys_crop):
            xf = x if unwarp is None else unwarp(x, y)
            k = key_vision.key_for_point(keys, xf, y, black_bottom)
            if k is not None:
                out.add(k.midi)
    return out


def dump_candidates(
    data: dict[str, Any],
    geo: key_vision.Geometry,
    unwarp: Callable[[float, float], float] | None = None,
) -> tuple[list[float], list[set[int]]]:
    """Frame times and fingertip MIDI sets of a ``dump`` JSON under ``geo``.

    ``unwarp`` overrides the geometry's own ``front_warp`` (``key_gaplines``).
    """
    keys = key_vision.build_keys_geo(geo)
    if unwarp is None and geo.front_warp is not None:
        unwarp = partial(key_vision.unwarp_x, geo)
    crop = tuple(data["crop"])
    times = [f["t"] for f in data["frames"]]
    cands = [
        frame_candidates(f["hands"], crop, geo.crop, keys, geo.black_bottom, unwarp)
        for f in data["frames"]
    ]
    return times, cands


def slim(hands: Sequence[Sequence[Sequence[float]]]) -> list[list[Any]]:
    """Keep only the fingertip landmarks (the rest becomes ``None``): enough to rescore, small."""
    return [[lm[i] if i in FINGERTIPS else None for i in range(len(lm))] for lm in hands]


def dump_window(
    media: Path,
    start_s: float,
    duration_s: float,
    fps: float,
    model: Path,
    y0: float = DUMP_CROP_Y0,
) -> dict[str, Any]:
    """Landmarks per frame for a clip (runs inside the mediapipe venv).

    ``y0`` is the top of the frame part the model sees, as a fraction of the frame height.
    """
    import key_frames  # noqa: PLC0415
    import numpy as np  # noqa: PLC0415

    mp = import_mediapipe()
    from mediapipe.tasks import python as mp_python  # noqa: PLC0415
    from mediapipe.tasks.python import vision  # noqa: PLC0415

    options = vision.HandLandmarkerOptions(
        base_options=mp_python.BaseOptions(model_asset_path=str(model)),
        running_mode=vision.RunningMode.VIDEO,
        num_hands=2,
        min_hand_detection_confidence=0.3,
        min_hand_presence_confidence=0.3,
        min_tracking_confidence=0.3,
    )
    crop = (0.0, y0, 1.0, 1.0)
    frames: list[dict[str, Any]] = []
    with vision.HandLandmarker.create_from_options(options) as lm:
        for t, rgb in key_frames.iter_frames(media, start_s, duration_s, fps, crop):
            img = mp.Image(image_format=mp.ImageFormat.SRGB, data=np.ascontiguousarray(rgb))
            res = lm.detect_for_video(img, int(round(t * 1000)))
            hands = [[(round(p.x, 4), round(p.y, 4)) for p in h] for h in res.hand_landmarks]
            frames.append({"t": round(t, 3), "hands": slim(hands)})
    return {"crop": crop, "fps": fps, "start_s": start_s, "frames": frames}


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("command", choices=["dump"])
    ap.add_argument("window", help="truth window id")
    ap.add_argument("--fps", type=float, default=30.0)
    ap.add_argument("--model", type=Path)
    ap.add_argument("--truth", type=Path, help="truth file (default: key_truth.json)")
    args = ap.parse_args(argv)
    import key_eval  # noqa: PLC0415
    import key_truth  # noqa: PLC0415

    truth = args.truth or key_truth.DEFAULT_TRUTH
    window = next(w for w in key_truth.load_truth(truth) if w.id == args.window)
    ctx = key_eval.WindowContext(window)
    cache_dir = ctx.cache_path().parent
    model = args.model or cache_dir.parent / "mediapipe-trial" / MODEL_NAME
    data = dump_window(ctx.media, ctx.clip_start, ctx.clip_duration, args.fps, model)
    out = cache_dir / f"{window.id}_hands.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(data), encoding="utf-8")
    print(f"{window.id}: {len(data['frames'])} frames -> {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
