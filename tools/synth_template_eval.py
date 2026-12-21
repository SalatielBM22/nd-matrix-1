#!/usr/bin/env python3
"""Score the template transcription of synth clips against the video-confirmed notes.

Per clip of ``docs/research/data/synth_template_clips.json``: the template notes
(``template_transcribe.py``, preset ``synth``), Transkun (raw and merged at 0.3 s), Dettato where a
stream exists, and the union / intersection of template and Transkun are scored with
``note_onset_eval`` (onset F1 at 50 and 100 ms with and without pitch, key / pitch-class / time
coverage). ``control`` replays the confirmed notes through the emulator and transcribes that audio
(known keys): with the templates' own voice, and with a different voice as a stand-in for hardware.

    python tools/synth_template_eval.py confirmed EVENTS.json --at-s 290 --out confirmed.json
    python tools/synth_template_eval.py evaluate --workdir W --clips-dir CLIPS --out results.json
    python tools/synth_template_eval.py control --workdir W --ns4 ns4 --backup B.ns4b --out c.json

Results and limits: ``docs/research/synth-template-transcription.md``.
"""

from __future__ import annotations

import argparse
import json
import statistics
import sys
from pathlib import Path
from typing import Any, Sequence

import emu_vs_hw
import note_offsets
import note_onset_eval as ne
import template_transcribe as tt

DATA = Path(__file__).resolve().parents[1] / "docs" / "research" / "data"
SPEC = DATA / "synth_template_clips.json"
MERGE_S = 0.3  # the merge gap the organ note used for Transkun re-triggers
UNION_TOL_S = 0.10  # onset window that makes two sources "the same note"
RENDER_FLAGS = ["--synth-chain", "strip", "--synth-p", "table"]
OTHER_VOICE_FLAGS = ["--synth-chain", "legacy"]  # a different emulator voice as hardware stand-in


def confirmed_media_time(doc: dict[str, Any], at_s: float) -> dict[str, Any]:
    """The confirmed notes of a ``video_ref.py notes`` clip file, in media time (derived only)."""
    keep = ("midi", "onset_s", "offset_s", "velocity", "snr_db")
    events = [
        {
            **{k: e[k] for k in keep if k in e},
            "onset_s": round(e["onset_s"] + at_s, 3),
            "offset_s": round(e["offset_s"] + at_s, 3),
        }
        for e in doc["events"]
        if e.get("confirmed")
    ]
    return {"events": events, "pedal": []}


def shift_keys(events: Sequence[dict[str, Any]], semitones: int) -> list[dict[str, Any]]:
    """Template keys as sounding pitch (``semitones`` = 12 * the program's octave shift)."""
    return [{**e, "midi": e["midi"] + semitones} for e in events]


def source_scores(
    truth: Sequence[dict[str, Any]], sources: dict[str, Sequence[dict[str, Any]]]
) -> dict[str, Any]:
    """Every source, plus the union and intersection of ``template`` and ``transkun``."""
    out = dict(sources)
    if "template" in sources and "transkun" in sources:
        t, k = list(sources["template"]), list(sources["transkun"])
        out["intersection"] = ne.intersection(t, k, UNION_TOL_S)
        out["union"] = ne.union(t, k, UNION_TOL_S)
    return {name: ne.score(truth, ev) for name, ev in out.items()}


def f1_differences(
    results: dict[str, Any], clips: Sequence[str], a: str, b: str, key: str
) -> dict[str, float]:
    """Paired bootstrap over clips of ``F1(a) - F1(b)`` (negative: ``a`` is worse)."""
    import note_source_eval

    xs = [results[c]["scores"][a][key]["f1"] for c in clips]
    ys = [results[c]["scores"][b][key]["f1"] for c in clips]
    return note_source_eval.paired_bootstrap(xs, ys)


def hw_path(clip: dict[str, Any], workdir: Path, clips_dir: Path) -> Path:
    hw = clip["hw"]
    return workdir / hw["segment"] / "hw.wav" if "segment" in hw else clips_dir / hw["file"]


def transcribe_clip(clip: dict[str, Any], workdir: Path, clips_dir: Path) -> list[dict[str, Any]]:
    """Template notes of the hardware clip, clip time, as sounding pitch."""
    tpl = workdir / ("t_" + clip["id"]) / "w.npz"
    w, lo = tt.load_templates(tpl)
    cfg, rate = tt.load_config(tpl), tt.load_rate(tpl)
    sr, x = emu_vs_hw.read_mono(hw_path(clip, workdir, clips_dir))
    doc = tt.transcribe(tt.resample(x, sr, rate), rate, w, lo, cfg)
    return shift_keys(doc["events"], clip["key_offset"])


def onset_bias_ms(truth: Sequence[dict[str, Any]], est: Sequence[dict[str, Any]]) -> float | None:
    """Median onset error (ms, positive = late) of same-pitch notes within 300 ms."""
    errs = []
    for t in truth:
        near = [e["onset_s"] - t["onset_s"] for e in est if e["midi"] == t["midi"]]
        near = [d for d in near if abs(d) <= 0.3]
        if near:
            errs.append(min(near, key=abs))
    return round(1000 * statistics.median(errs), 1) if errs else None


def evaluate(spec: dict[str, Any], workdir: Path, clips_dir: Path) -> dict[str, Any]:
    results: dict[str, Any] = {}
    for clip in spec["clips"]:
        at, dur = clip["at_s"], clip["duration_s"]
        truth_doc = json.loads((DATA / clip["truth"]).read_text(encoding="utf-8"))
        truth = ne.window(truth_doc["events"], at, dur)
        tk = json.loads((DATA / f"piano_events_{clip['video']}.json").read_text(encoding="utf-8"))
        tk_win = ne.window(tk["events"], at, dur)
        sources = {
            "template": transcribe_clip(clip, workdir, clips_dir),
            "transkun": tk_win,
            "transkun_merged": note_offsets.merge_retriggers(tk_win, MERGE_S),
        }
        if "dettato" in clip:
            dt = json.loads((DATA / clip["dettato"]).read_text(encoding="utf-8"))
            sources["dettato"] = ne.window(dt["events"], at, dur)
        scores = source_scores(truth, sources)
        flags = {k: ne.matched_flags(truth, sources[k], 0.10) for k in ("template", "transkun")}
        results[clip["id"]] = {
            "role": clip["role"],
            "n_truth": len(truth),
            "key_offset": clip["key_offset"],
            "scores": scores,
            "onset_bias_ms": {k: onset_bias_ms(truth, v) for k, v in sources.items()},
            "recall_100ms_template_minus_transkun": ne.paired_recall_bootstrap(
                flags["template"], flags["transkun"]
            ),
        }
    return results


def main(argv: Sequence[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("confirmed", help="Confirmed notes of a video_ref clip file, media time.")
    c.add_argument("events")
    c.add_argument("--at-s", type=float, required=True)
    c.add_argument("--out", required=True)
    e = sub.add_parser("evaluate", help="Score every clip of the spec.")
    e.add_argument("--workdir", required=True)
    e.add_argument("--clips-dir", required=True)
    e.add_argument("--spec", default=str(SPEC))
    e.add_argument("--out", required=True)
    k = sub.add_parser("control", help="Transcribe emulator renders of the confirmed notes.")
    k.add_argument("--workdir", required=True)
    k.add_argument("--ns4", required=True)
    k.add_argument("--backup", required=True)
    k.add_argument("--spec", default=str(SPEC))
    k.add_argument("--out", required=True)
    a = ap.parse_args(argv)
    if a.cmd == "confirmed":
        doc = json.loads(Path(a.events).read_text(encoding="utf-8"))
        out = confirmed_media_time(doc, a.at_s)
        Path(a.out).write_text(json.dumps(out) + "\n", encoding="utf-8")
        print(json.dumps({"confirmed": len(out["events"])}))
        return 0
    spec = json.loads(Path(a.spec).read_text(encoding="utf-8"))
    if a.cmd == "evaluate":
        res = evaluate(spec, Path(a.workdir), Path(a.clips_dir))
        Path(a.out).write_text(json.dumps(res, indent=1) + "\n", encoding="utf-8")
        return 0
    import synth_template_control

    res = synth_template_control.run(spec, Path(a.workdir), a.ns4, a.backup)
    Path(a.out).write_text(json.dumps(res, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
