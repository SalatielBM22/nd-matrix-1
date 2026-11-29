#!/usr/bin/env python3
"""Hardware clip vs fast engine vs exact LLE engine, scored with ``audio_compare``.

For every segment of ``docs/research/data/hw_compare_segments.json`` (program, clip start, notes
played, scored window): cut the 48 kHz hardware clip out of the local demo video, render the same
notes with the fast engine (``ns4 render-patch``) and with the exact LLE engine
(``lle_engine_run``, resampled from 43,402.34 Hz to 48 kHz), cut all three to the scored window and
score fast and LLE against the clip. Audio stays in ``--workdir`` (git-ignored, never committed).
Procedure, metrics that survive a lossy clip, and results: ``docs/research/hardware-comparison.md``.

    python tools/hw_compare.py --video V.webm --backup B.ns4b --workdir target/hwcmp \
        --ns4 target/release/ns4 --audio-compare target/release/audio_compare \
        --lle-run target/release/lle_engine_run --lle-dir target/lle_img \
        [--only ID ...] [--skip-lle]
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any, Sequence

import hw_compare_core as core

DEFAULT_SPEC = Path("docs/research/data/hw_compare_segments.json")
CODEC_HELP = "also score the clip against its own libopus re-encode (e.g. 128k 32k)"
ENGINES = ("fast", "lle", "codec_128k", "codec_32k")


def run(cmd: Sequence[str], check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run([str(c) for c in cmd], check=check, capture_output=True, text=True)


def exe(name: str) -> Path:
    """Resolves a binary path (a relative path without `.exe` fails in CreateProcess on Windows)."""
    q = Path(name)
    for cand in (q, q.with_name(q.name + ".exe")):
        if cand.is_file():
            return cand.resolve()
    found = shutil.which(name)
    if found is None:
        raise SystemExit(f"binary not found: {name} (build it with cargo build --release)")
    return Path(found)


def extract_clip(video: str, seg: dict[str, Any], out: Path) -> Path:
    """48 kHz stereo float WAV of the segment (audio only, `ffmpeg` on PATH).

    An existing ``out`` is reused without checking it against the segment (stale-file risk).
    """
    if not out.exists():
        ffmpeg = shutil.which("ffmpeg")
        if ffmpeg is None:
            raise SystemExit("ffmpeg not found on PATH")
        run(
            [ffmpeg, "-v", "error", "-y", "-ss", seg["at_s"], "-t", seg["duration_s"], "-i", video]
            + ["-vn", "-ac", "2", "-ar", "48000", "-c:a", "pcm_f32le", out]
        )
    return out


def render_fast(args: argparse.Namespace, seg: dict[str, Any], work: Path) -> Path:
    events = work / "events.json"
    events.write_text(json.dumps(core.note_events(seg)), encoding="utf-8")
    out = work / "fast.wav"
    run(
        [exe(args.ns4), "render-patch", seg["entry"], "--backup", args.backup]
        + ["--events", events, "--velocity", seg.get("velocity", 100), "--wav", out]
        + seg.get("flags", [])
    )
    return out


def render_lle(args: argparse.Namespace, seg: dict[str, Any], work: Path) -> Path:
    """Exact engine, slower than real time (`docs/research/lle-engine-run.md`).

    An existing ``lle.wav`` is reused without checking notes, program, binary or images.
    """
    out = work / "lle.wav"
    if out.exists():  # a render takes minutes; delete the file to redo it
        return out
    raw = work / "lle_raw.wav"
    cmd = [exe(args.lle_run), "--dir", args.lle_dir, "--runs", 1]
    cmd += ["--ticks", core.lle_ticks(seg, args.lle_tail_s), "--wav", raw]
    cmd += core.lle_note_args(seg, seg.get("velocity", 100))
    (work / "lle.log").write_text(run(cmd).stdout, encoding="utf-8")
    rate, x = core.read_wav(raw)
    if abs(rate - core.LLE_FRAME_RATE_HZ) > 1:
        raise SystemExit(f"{raw}: header rate {rate}, expected {core.LLE_FRAME_RATE_HZ} Hz")
    # the header holds the truncated integer rate: resample from the exact one
    core.write_wav_f32(out, core.resample_to(x, core.LLE_FRAME_RATE_HZ, 48000), 48000)
    return out


def reencode(hw: Path, bitrate: str) -> Path:
    """The clip through libopus at ``bitrate`` and back to 48 kHz float: the codec's own error."""
    ffmpeg = shutil.which("ffmpeg")
    if ffmpeg is None:
        raise SystemExit("ffmpeg not found on PATH")
    opus, out = hw.with_name(f"codec_{bitrate}.opus"), hw.with_name(f"codec_{bitrate}.wav")
    run(
        [
            ffmpeg,
            "-v",
            "error",
            "-y",
            "-i",
            hw,
            "-c:a",
            "libopus",
            "-b:a",
            bitrate,
            "-f",
            "ogg",
            opus,
        ]
    )
    run(
        [
            ffmpeg,
            "-v",
            "error",
            "-y",
            "-i",
            opus,
            "-ar",
            "48000",
            "-ac",
            "2",
            "-c:a",
            "pcm_f32le",
            out,
        ]
    )
    return out


def score(args: argparse.Namespace, seg: dict[str, Any], hw: Path, test: Path, tag: str) -> dict:
    """Cuts clip and render to the scored window and runs ``audio_compare``."""
    work = test.parent
    win = seg["window_s"]
    paths = {}
    for name, src in (("hw", hw), ("test", test)):
        rate, x = core.read_wav(src)
        if x.shape[1] == 1:
            x = x.repeat(2, axis=1)
        paths[name] = work / f"{tag}_{name}_win.wav"
        core.write_wav_f32(paths[name], core.cut_window(x, rate, win), rate)
    js = work / f"{tag}_compare.json"
    run(
        [exe(args.audio_compare), paths["hw"], paths["test"], "--json-out", js]
        + ["--search-lag", 480, "--max-lag", 480],
        check=False,
    )
    return core.score_row(core.load_report(js))


def run_segment(args: argparse.Namespace, seg: dict[str, Any]) -> dict[str, Any]:
    work = Path(args.workdir) / seg["id"]
    work.mkdir(parents=True, exist_ok=True)
    hw = extract_clip(args.video, seg, work / "hw.wav")
    row: dict[str, Any] = {
        "id": seg["id"],
        "program": seg.get("program"),
        "window_s": seg["window_s"],
    }
    renders = {} if args.skip_fast else {"fast": lambda: render_fast(args, seg, work)}
    if not args.skip_lle:
        renders["lle"] = lambda: render_lle(args, seg, work)
    for engine, render in renders.items():
        row[engine] = score(args, seg, hw, render(), engine)
    for bitrate in args.codec_floor:
        row[f"codec_{bitrate}"] = score(args, seg, hw, reencode(hw, bitrate), f"codec_{bitrate}")
    return row


def markdown(rows: list[dict[str, Any]]) -> str:
    """Result table: per segment and engine, the level-free shape score first.

    The decay difference stays in the JSON only: ``audio_compare`` fits it from the loudest 10 ms
    hop to the last hop above -80 dB, so a window cut out of a steady note can read an edge
    artefact (a flat render shows -26 dB/s in `docs/research/hardware-comparison.md`).
    """
    head = "| Segment | Engine | Status | Shape dB | Tilt dB/oct | Level dB | Corr |\n"
    out = [head + "|---|---|---|---|---|---|---|"]
    for r in rows:
        for eng in ENGINES:
            s = r.get(eng)
            if s is None:
                continue
            cells = [s.get(k) for k in ("shape_mean_abs_db", "tilt_db_oct", "rms_diff_db", "corr")]
            vals = " | ".join("-" if c is None else str(c) for c in cells)
            out.append(f"| {r['id']} | {eng} | {s['status']} | {vals} |")
    return "\n".join(out)


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("--video", required=True, help="local demo video (.webm)")
    p.add_argument("--backup", required=True, help="factory .ns4b backup (programs)")
    p.add_argument("--workdir", required=True, help="scratch dir (git-ignored), e.g. target/hwcmp")
    p.add_argument("--spec", default=str(DEFAULT_SPEC))
    p.add_argument("--ns4", default="target/release/ns4")
    p.add_argument("--audio-compare", default="target/release/audio_compare")
    p.add_argument("--lle-run", default="target/release/lle_engine_run")
    p.add_argument("--lle-dir", default="target/lle_img", help="image dir of nord_lle::load")
    p.add_argument("--lle-tail-s", type=float, default=0.0, help="extra seconds after the clip")
    p.add_argument("--skip-lle", action="store_true", help="fast engine only")
    p.add_argument("--codec-floor", nargs="*", default=[], metavar="BITRATE", help=CODEC_HELP)
    p.add_argument("--skip-fast", action="store_true", help="exact engine only")
    p.add_argument("--only", nargs="*", help="segment ids")
    p.add_argument("--out", help="write the result JSON here")
    return p


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    spec = core.validate_spec(json.loads(Path(args.spec).read_text(encoding="utf-8")))
    segs = [s for s in spec["segments"] if not args.only or s["id"] in args.only]
    rows = [run_segment(args, s) for s in segs]
    if args.out:
        Path(args.out).write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    print(markdown(rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
