#!/usr/bin/env python3
"""The DSoundman truth windows (``key_truth_v2.json``): geometry, derived data and fingertips.

Each window carries its own horizontal key geometry (``label_geometry``, black-key fit) and each
video its key rows (``key_geometry_ds.json``). Derived per-window numbers (audio events, fingertip
landmarks, key-edge proposals) live in ``docs/research/data/key_ds/``.

    .reference/mediapipe-trial/venv/Scripts/python.exe -I tools/key_ds.py dump [window-id ...]
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))  # `python -I` drops the script dir

import key_truth  # noqa: E402
import key_vision  # noqa: E402

DATA = Path(__file__).resolve().parents[1] / "docs" / "research" / "data"
TRUTH = DATA / "key_truth_v2.json"
GEOMETRY = DATA / "key_geometry_ds.json"
STORE = DATA / "key_ds"
DUMP_MARGIN = 0.1  # ASSUMED: frame height above the keys kept for the hand model


@dataclass(frozen=True)
class Box:
    """A time and pitch region where the picture could not be read."""

    start_s: float
    end_s: float
    midi_lo: int
    midi_hi: int

    def holds(self, midi: int, onset_s: float) -> bool:
        return self.start_s <= onset_s <= self.end_s and self.midi_lo <= midi <= self.midi_hi


@dataclass(frozen=True)
class DsWindow:
    truth: key_truth.TruthWindow
    split: str  # "dev" or "heldout"
    ignore: tuple[Box, ...]
    x_c_m1: float  # left edge of the C of MIDI 0, pixels of the full frame
    wk: float  # white key width, pixels of the full frame
    rows: dict[str, Any]  # top, black_bottom, front, band (frame pixels)
    frame: tuple[int, int]
    sound: str = "piano"  # "piano", "organ" or "synth"

    @property
    def id(self) -> str:
        return self.truth.id

    @property
    def video(self) -> str:
        return self.truth.video

    @property
    def geometry(self) -> key_vision.Geometry:
        """Keys over the crop from the black-key back ends to the white-key front edge."""
        width, height = self.frame
        top, black, front = self.rows["top"], self.rows["black_bottom"], self.rows["front"]
        return key_vision.Geometry(
            name=f"ds_{self.id}",
            crop=(0.0, top / height, 1.0, front / height),
            c_midi=24,
            c_left=(self.x_c_m1 + 14 * self.wk) / width,
            wk=self.wk / width,
            midi_lo=21,
            midi_hi=108,
            black_bottom=(black - top) / (front - top),
            panel_strip=0.0,
            provenance="EMPIRICAL",
        )


def load_windows(truth: Path = TRUTH, geometry: Path = GEOMETRY) -> list[DsWindow]:
    notes = {w.id: w for w in key_truth.load_truth(truth)}
    raw = json.loads(Path(truth).read_text(encoding="utf-8"))
    geo = json.loads(Path(geometry).read_text(encoding="utf-8"))
    out = []
    for w in raw["windows"]:
        out.append(
            DsWindow(
                truth=notes[w["id"]],
                split=w["split"],
                ignore=tuple(
                    Box(b["start_s"], b["end_s"], b["midi_lo"], b["midi_hi"]) for b in w["ignore"]
                ),
                x_c_m1=w["label_geometry"]["x_c_m1"],
                wk=w["label_geometry"]["wk"],
                rows=geo["videos"][w["video"]],
                frame=tuple(geo["frame"]),
                sound=geo["sound"][w["id"]],
            )
        )
    return out


def read(window_id: str, kind: str, store: Path = STORE) -> Any:
    """Derived data ``<window>_<kind>.json``."""
    return json.loads((Path(store) / f"{window_id}_{kind}.json").read_text(encoding="utf-8"))


def write(window_id: str, kind: str, data: Any, store: Path = STORE) -> Path:
    path = Path(store) / f"{window_id}_{kind}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n")
    return path


def dump(windows: Sequence[DsWindow], model: Path | None = None, store: Path = STORE) -> None:
    """Fingertip landmarks of each window (needs the clips and the MediaPipe venv)."""
    import key_eval  # noqa: PLC0415
    import key_hands  # noqa: PLC0415

    for w in windows:
        media = key_eval.locate_media(w.video)
        weights = model or media
        if model is None:
            root = next(p for p in media.parents if p.name == ".reference")
            weights = root / "mediapipe-trial" / key_hands.MODEL_NAME
        start, duration = w.truth.clip()
        y0 = max(0.0, round(w.rows["top"] / w.frame[1] - DUMP_MARGIN, 3))
        data = key_hands.dump_window(media, start, duration, 30.0, weights, y0=y0)
        write(w.id, "hands", data, store)
        print(f"{w.id}: {len(data['frames'])} frames")


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("command", choices=["dump"])
    ap.add_argument("windows", nargs="*", help="window ids (default: all)")
    args = ap.parse_args(argv)
    windows = [w for w in load_windows() if not args.windows or w.id in args.windows]
    dump(windows)
    return 0


if __name__ == "__main__":
    sys.exit(main())
