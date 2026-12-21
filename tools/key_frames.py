"""Decode cropped keyboard frames of a video clip through one ffmpeg pipe.

``iter_frames`` reproduces the frames of ``video_ref.detect_played_notes`` (same ``fps``, ``crop``
and ``scale=1920:-1`` filter chain, lossless RGB instead of PNG files) at any rate, so detector
variants can be compared on identical pixels. Nothing is written to disk.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from collections.abc import Iterator
from pathlib import Path

import numpy as np

OUT_WIDTH = 1920


def _binary(name: str) -> str:
    path = shutil.which(name)
    if not path:
        raise FileNotFoundError(f"'{name}' not found in PATH")
    return path


def probe_size(video: Path) -> tuple[int, int]:
    """(width, height) of the first video stream."""
    out = subprocess.run(
        [
            _binary("ffprobe"),
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "json",
            str(video),
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    s = json.loads(out)["streams"][0]
    return int(s["width"]), int(s["height"])


def crop_filter(crop: tuple[float, float, float, float]) -> str:
    x0, y0, x1, y1 = crop
    return f"crop=iw*{x1 - x0:.4f}:ih*{y1 - y0:.4f}:iw*{x0:.4f}:ih*{y0:.4f}"


def frame_shape(size: tuple[int, int], crop: tuple[float, float, float, float]) -> tuple[int, int]:
    """(height, width) after crop and ``scale=1920:-1`` (ffmpeg floors odd heights to even... -1
    keeps the aspect ratio rounded to the nearest integer; ``-2`` would force even, not used)."""
    w, h = size
    x0, y0, x1, y1 = crop
    # ffmpeg evaluates the 4-decimal strings of ``crop_filter``, not the raw floats
    cw = int(w * float(f"{x1 - x0:.4f}"))
    ch = int(h * float(f"{y1 - y0:.4f}"))
    return round(OUT_WIDTH * ch / cw), OUT_WIDTH


def iter_frames(
    video: Path,
    start_s: float,
    duration_s: float,
    fps: float,
    crop: tuple[float, float, float, float],
    size: tuple[int, int] | None = None,
) -> Iterator[tuple[float, np.ndarray]]:
    """Yield ``(time_s, HxWx3 uint8)`` for frame ``k`` at ``start_s + k / fps``."""
    size = size or probe_size(video)
    height, width = frame_shape(size, crop)
    vf = f"fps={fps},{crop_filter(crop)},scale={OUT_WIDTH}:-1"
    proc = subprocess.Popen(
        [
            _binary("ffmpeg"),
            "-v",
            "error",
            "-ss",
            f"{start_s:.3f}",
            "-t",
            f"{duration_s:.3f}",
            "-i",
            str(video),
            "-an",
            "-vf",
            vf,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    assert proc.stdout is not None
    n = height * width * 3
    k = 0
    try:
        while True:
            buf = proc.stdout.read(n)
            if len(buf) < n:
                break
            yield start_s + k / fps, np.frombuffer(buf, dtype=np.uint8).reshape(height, width, 3)
            k += 1
    finally:
        proc.stdout.close()
        proc.kill()
        proc.wait()
