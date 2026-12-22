"""Organ against piano level inside one hardware video (OQ24, D113, D334).

One recording plays the organ section alone and the piano section alone with both layer faders at
0.0 dB. The same notes are rendered natively with the identified presets, and for each window the
level difference video minus native is taken. The unknown upload gain cancels in

    error = (video organ - video piano) - (native organ - native piano)     [dB]

which is positive when the native organ is too quiet against the native piano.

    uv run python -I -c "import sys; sys.path.insert(0,'tools'); \
      import organ_piano_video_level as m; m.main()" --video V --backup B --ns4 NS4 --work W --out J

Vendor audio and every render stay in ``--work`` (never committed); ``--out`` holds numbers only.
Provenance: EMPIRICAL (measurement script; the spec file records what was read from the video).
"""

from __future__ import annotations

import argparse
import copy
import json
import subprocess
import sys
from pathlib import Path
from typing import Any, Sequence

import numpy as np
from emu_vs_hw import apply_edits
from organ_piano_video_metrics import (
    crest_db,
    level_delta,
    pitch_match,
    shape_distance,
)

SR = 48_000
SECTION_BITS = {"organ": 4, "piano": 2}  # `global.section_enable_i`, EMPIRICAL
DEFAULT_SPEC = Path("docs/research/data/organ_piano_video_level.json")


def nord_name_hash(stem: str) -> int:
    """Port of ``nord_name_hash`` (`cbin/presets.rs`): the sample reference of a piano layer."""
    mul = 0x5BD1E995
    data = stem.encode()
    h = len(data)
    whole = len(data) // 4 * 4
    for i in range(0, whole, 4):
        k = (int.from_bytes(data[i : i + 4], "big") * mul) & 0xFFFFFFFF
        k = ((k ^ (k >> 24)) * mul) & 0xFFFFFFFF
        h = ((h * mul) & 0xFFFFFFFF) ^ k
    rem = data[whole:]
    if len(rem) == 3:
        h ^= rem[2] << 16
    if len(rem) >= 2:
        h ^= rem[1] << 8
    if rem:
        h = ((h ^ rem[0]) * mul) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * mul) & 0xFFFFFFFF
    h ^= h >> 15
    return h or 1


def truth_events(
    truth: dict[str, Any], detected: Sequence[dict[str, Any]], clip_start: float
) -> tuple[list[dict[str, Any]], int]:
    """Truth onsets with releases from a detector (same key, onset within 0.15 s).

    Returns the events, timed from ``clip_start``, and how many had no detector release (those
    are held 0.3 s).
    """
    events, missing = [], 0
    for note in truth["notes"]:
        near = [
            d
            for d in detected
            if d["midi"] == note["midi"] and abs(d["onset_s"] - note["onset_s"]) <= 0.15
        ]
        if near:
            off = min(near, key=lambda d: abs(d["onset_s"] - note["onset_s"]))["offset_s"]
        else:
            off, missing = note["onset_s"] + 0.3, missing + 1
        events.append(
            {
                "midi": note["midi"],
                "onset_s": round(note["onset_s"] - clip_start, 3),
                "offset_s": round(max(off, note["onset_s"] + 0.05) - clip_start, 3),
            }
        )
    return events, missing


def shift_events(
    events: Sequence[dict[str, Any]], pedal: Sequence[dict[str, Any]], clip: Sequence[float]
) -> dict[str, Any]:
    """Cuts a note and pedal stream (video seconds) to ``clip``; a held pedal is carried in."""
    t0, t1 = clip
    notes = [
        {**e, "onset_s": round(e["onset_s"] - t0, 3), "offset_s": round(e["offset_s"] - t0, 3)}
        for e in events
        if t0 <= e["onset_s"] < t1
    ]
    held = [p["value"] for p in pedal if p["t"] < t0]
    out = [{"t": 0.0, "value": held[-1]}] if held else []
    out += [{"t": round(p["t"] - t0, 3), "value": p["value"]} for p in pedal if t0 <= p["t"] < t1]
    return {"events": notes, "pedal": out}


def with_velocity(stream: dict[str, Any], velocity: int | None, offset: int) -> dict[str, Any]:
    """A uniform ``velocity``, or the stream's own velocities moved by ``offset`` (1..=127)."""
    out = copy.deepcopy(stream)
    for e in out["events"]:
        v = velocity if velocity is not None else e.get("velocity", 100) + offset
        e["velocity"] = min(127, max(1, v))
    return out


def transposed(stream: dict[str, Any], semitones: int) -> dict[str, Any]:
    """Every key moved by ``semitones``: a wrong note list on purpose, the control of the match."""
    out = copy.deepcopy(stream)
    for e in out["events"]:
        e["midi"] += semitones
    return out


def program_doc(
    base: dict[str, Any], section: str, preset: dict[str, Any], edits: dict[str, Any]
) -> dict[str, Any]:
    """The base program with one section replaced by a preset, alone in scene I."""
    doc = copy.deepcopy(base)
    doc[section].update(copy.deepcopy(preset))
    doc["global"]["section_enable_i"] = SECTION_BITS[section]
    apply_edits(doc, edits)
    return doc


def window_edits(window: dict[str, Any]) -> dict[str, Any]:
    """The spec's edits, plus the reference of a piano sample dialled over the preset."""
    edits = dict(window.get("set", {}))
    if "sample" in window:
        edits["piano.layer_a.name_hash"] = nord_name_hash(window["sample"])
        edits["piano.layer_a.category"] = window["category"]
    return edits


def post_gain(audio: np.ndarray, gain_db: float) -> np.ndarray:
    """A linear gain on a finished render, for a stage the native render does not run.

    Valid only for a stage that is a constant gain in front of linear stages, such as the FX1
    per-bus words on the piano (``docs/research/organ-fx1-bus.md``).
    """
    return audio * 10.0 ** (gain_db / 20.0)


def run(cmd: Sequence[str | Path]) -> str:
    return subprocess.run(
        [str(c) for c in cmd], check=True, capture_output=True, text=True, encoding="utf-8"
    ).stdout


def decode(path: Path, start: float | None = None, duration: float | None = None) -> np.ndarray:
    """``(n, 2)`` float samples of any media file at ``SR`` through ffmpeg."""
    cmd = ["ffmpeg", "-nostdin", "-v", "error"]
    if start is not None:
        cmd += ["-ss", str(start), "-t", str(duration)]
    cmd += ["-i", str(path), "-vn", "-ac", "2", "-ar", str(SR), "-f", "f32le", "-"]
    raw = subprocess.run(cmd, check=True, capture_output=True).stdout
    return np.frombuffer(raw, dtype="<f4").reshape(-1, 2).astype(np.float64)


class Renderer:
    """Builds program files from backup entries and renders them with ``ns4 render-patch``."""

    def __init__(self, ns4: str, backup: str, work: Path):
        self.ns4, self.backup, self.work = str(Path(ns4).resolve()), backup, work
        work.mkdir(parents=True, exist_ok=True)

    def entry_json(self, entry: str) -> dict[str, Any]:
        src = self.work / ("entry" + Path(entry).suffix)
        run([self.ns4, "backup", self.backup, "--extract", entry, src])
        return json.loads(run([self.ns4, "inspect", src, "--json"]))

    def program(self, name: str, doc: dict[str, Any]) -> Path:
        js, out = self.work / f"{name}.json", self.work / f"{name}.ns4p"
        js.write_text(json.dumps(doc), encoding="utf-8")
        run([self.ns4, "convert", js, "--to-ns4p", out])
        return out

    def render(
        self, name: str, program: Path, stream: dict[str, Any], seconds: float, flags: Sequence[str]
    ) -> np.ndarray:
        events, wav = self.work / f"{name}.events.json", self.work / f"{name}.wav"
        events.write_text(json.dumps(stream), encoding="utf-8")
        cmd = [self.ns4, "render-patch", "x", "--backup", self.backup, "--program-file", program]
        cmd += ["--events", events, "--frames", int(seconds * SR), "--wav", wav, *flags]
        out = run(cmd)
        if "piano_a: None" in out and '"section_enable_i": 2' in program.with_suffix(
            ".json"
        ).read_text(encoding="utf-8"):
            raise RuntimeError(f"{name}: the piano sample was not found in the backup")
        return decode(wav)


def window_stream(window: dict[str, Any], data_dir: Path) -> tuple[dict[str, Any], int]:
    """The note stream of a window, timed from its clip start, and its missing releases."""
    notes = window["notes"]
    if "truth" not in notes:
        return shift_events(notes["events"], notes.get("pedal", []), window["clip"]), 0
    truth_file = json.loads((data_dir / "key_truth_v2.json").read_text(encoding="utf-8"))
    truth = next(w for w in truth_file["windows"] if w["id"] == notes["truth"])
    detected = json.loads((data_dir / notes["releases"]).read_text(encoding="utf-8"))
    events, missing = truth_events(truth, detected, window["clip"][0])
    return {"events": events, "pedal": []}, missing


def measure(
    renderer: Renderer,
    window: dict[str, Any],
    variant: dict[str, Any],
    base: dict[str, Any],
    video: np.ndarray,
    stream: dict[str, Any],
) -> dict[str, Any]:
    """One window under one variant: level delta, shape, pitch match and crest."""
    name = f"{window['id']}__{variant['label']}"
    preset = renderer.entry_json(window["preset"])
    edits = {**window_edits(window), **variant.get("set", {})}
    program = renderer.program(name, program_doc(base, window["section"], preset, edits))
    if "velocity" in variant or "velocity_offset" in variant:
        stream = with_velocity(stream, variant.get("velocity"), variant.get("velocity_offset", 0))
    if "transpose" in variant:
        stream = transposed(stream, variant["transpose"])
    clip0, clip1 = window["clip"]
    native = renderer.render(name, program, stream, clip1 - clip0, variant.get("flags", []))
    native = post_gain(native, variant.get("gain_db", 0.0))
    a, b = (int(round((t - clip0) * SR)) for t in window["measure"])
    hw, emu = video[a:b], native[a:b]
    row = level_delta(hw, emu, SR, window["measure"][0], window.get("exclude", []))
    row |= {"shape_db": shape_distance(hw, emu, SR), "pitch_match": pitch_match(hw, emu, SR)}
    row["crest_video_db"] = crest_db(hw)
    return {
        "window": window["id"],
        "variant": variant["label"],
        **row,
        "crest_native_db": crest_db(emu),
    }


def balance(
    rows: Sequence[dict[str, Any]], pairs: Sequence[dict[str, str]]
) -> list[dict[str, Any]]:
    """``error_db`` = video-minus-native of the organ window minus that of the piano window."""
    by = {(r["window"], r["variant"]): r for r in rows}
    out = []
    for p in pairs:
        o = by.get((p["organ"], p["organ_variant"]))
        q = by.get((p["piano"], p["piano_variant"]))
        if o and q:
            out.append(
                {
                    **p,
                    "error_db": round(o["delta_db"] - q["delta_db"], 2),
                    "error_median_db": round(o["median_db"] - q["median_db"], 2),
                }
            )
    return out


def expand_pairs(spec: dict[str, Any]) -> list[dict[str, str]]:
    """Every organ variant against every piano variant named in ``spec['pairs']``."""
    return [
        {"organ": o, "organ_variant": ov, "piano": q, "piano_variant": qv}
        for o in spec["pairs"]["organ"]
        for q in spec["pairs"]["piano"]
        for ov, qv in spec["pairs"]["variants"]
    ]


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--video", required=True)
    p.add_argument("--backup", required=True)
    p.add_argument("--ns4", default="target/release/ns4")
    p.add_argument("--spec", default=str(DEFAULT_SPEC))
    p.add_argument("--work", required=True, help="Scratch directory (never committed).")
    p.add_argument("--out", help="Result JSON (numbers only).")
    p.add_argument("--only", nargs="*", help="Window ids to run.")
    return p


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    spec_path = Path(args.spec)
    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    renderer = Renderer(args.ns4, args.backup, Path(args.work))
    base = renderer.entry_json(spec["base"])
    rows, missing = [], {}
    for window in spec["windows"]:
        if args.only and window["id"] not in args.only:
            continue
        clip0, clip1 = window["clip"]
        video = decode(Path(args.video), clip0, clip1 - clip0)
        stream, missing[window["id"]] = window_stream(window, spec_path.parent)
        for variant in spec["variants"][window["section"]] + window.get("variants", []):
            rows.append(measure(renderer, window, variant, base, video, stream))
            print(json.dumps(rows[-1]), flush=True)
    result = {
        "video": spec["video"],
        "missing_releases": missing,
        "windows": rows,
        "balance": balance(rows, expand_pairs(spec)),
    }
    if args.out:
        Path(args.out).write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
