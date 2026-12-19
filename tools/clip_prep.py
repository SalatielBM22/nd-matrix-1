#!/usr/bin/env python3
"""Reference packs: what a hardware clip can and cannot be compared on.

A pack names the clip type from the decoded program (``classify_program``), the key intervals
from the video-confirmed notes, the notes at least two transcribers agree on, and flags. It
decides how ``emu_vs_hw.py`` should replay the clip:

* ``key`` (piano, EP, mixed): replay transcribed notes;
* ``organ`` (organ section only): replay transcribed notes with ``--merge-gap`` and report a
  range across sources;
* ``arp`` (a synth layer with arpeggiator or pattern is audible): replay the *held keys*
  (``held_keys_stream``) and compare with ``tools/clip_metrics.py``, never with note F1.

``range_report`` turns the per-source ``emu_vs_hw`` scores of one clip into a range and flags
clips whose sources disagree (the clip result then depends on the note source).
Earlier negative results: Transkun synth adapters (D113) and
``synth-transcription-muscriptor.md``.
"""

from __future__ import annotations

import argparse
import json
import statistics
import sys
from pathlib import Path
from typing import Any, Sequence

import note_offsets

SECTION_SYNTH, SECTION_PIANO, SECTION_ORGAN = (
    1,
    2,
    4,
)  # VERIFIED: section_enable_i of Boxxx 3, Dual Gates 1, Vox 4
LAYERS = ("layer_a", "layer_b", "layer_c")
MAX_SPREAD = (
    3.0  # ASSUMED: a gap-score spread above 3 points across sources is not a note-source detail
)


def classify_program(doc: dict[str, Any]) -> str:
    """``arp``, ``organ`` or ``key`` from the decoded program JSON (scene I sections)."""
    sec = int(doc["global"]["section_enable_i"])
    if sec & SECTION_SYNTH:
        for name in LAYERS:
            layer = doc["synth"][name]
            if layer.get("arp_enabled") or layer.get("pattern", {}).get("enabled"):
                return "arp"
    if sec == SECTION_ORGAN:
        return "organ"
    return "key"


def key_intervals(notes: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    """Consecutive intervals of a constant held key set, from note onsets and offsets."""
    edges = sorted({t for n in notes for t in (n["onset_s"], n["offset_s"])})
    out: list[dict[str, Any]] = []
    for a, b in zip(edges, edges[1:]):
        keys = sorted({n["midi"] for n in notes if n["onset_s"] <= a and n["offset_s"] >= b})
        if keys:
            out.append({"start": a, "end": b, "keys": keys})
    return out


def held_keys_stream(intervals: Sequence[dict[str, Any]], velocity: int = 90) -> dict[str, Any]:
    """One long note per key and run of consecutive intervals that hold it (the arp input)."""
    runs: dict[int, list[float]] = {}
    events: list[dict[str, Any]] = []
    for iv in intervals:
        for k in iv["keys"]:
            run = runs.get(k)
            if run and abs(run[1] - iv["start"]) < 1e-6:
                run[1] = iv["end"]
            else:
                if run:
                    events.append(_held(k, run, velocity))
                runs[k] = [iv["start"], iv["end"]]
    events += [_held(k, r, velocity) for k, r in runs.items()]
    events.sort(key=lambda e: (e["onset_s"], e["midi"]))
    return {"source": "held-keys", "events": events, "pedal": []}


def _held(key: int, run: Sequence[float], velocity: int) -> dict[str, Any]:
    return {"midi": key, "onset_s": run[0], "offset_s": run[1], "velocity": velocity}


def consensus(
    streams: dict[str, list[dict[str, Any]]], tol: float = 0.05, min_sources: int = 2
) -> dict[str, Any]:
    """Notes (same MIDI number, onset within ``tol``) found by at least ``min_sources`` sources.

    The first source listed supplies the time; the velocity is the median. Unmatched pairs
    with equal onset and pitch class but another octave are counted in ``octave_conflicts``
    (not kept).
    """
    names = list(streams)
    kept: list[dict[str, Any]] = []
    used: dict[str, set[int]] = {n: set() for n in names}
    for i, name in enumerate(names):
        for ai, a in enumerate(streams[name]):
            if ai in used[name]:
                continue
            group, vels = [name], [a["velocity"]]
            used[name].add(ai)
            for other in names[i + 1 :]:
                for bi, b in enumerate(streams[other]):
                    if bi not in used[other] and b["midi"] == a["midi"]:
                        if abs(b["onset_s"] - a["onset_s"]) <= tol:
                            used[other].add(bi)
                            group.append(other)
                            vels.append(b["velocity"])
                            break
            if len(group) >= min_sources:
                kept.append({**a, "velocity": int(statistics.median(vels)), "sources": group})
    kept.sort(key=lambda e: (e["onset_s"], e["midi"]))
    return {"events": kept, "octave_conflicts": _octave_conflicts(streams, kept, tol)}


def _octave_conflicts(
    streams: dict[str, list[dict[str, Any]]], kept: Sequence[dict[str, Any]], tol: float
) -> int:
    """Pairs of notes from two sources, both outside every kept note, one pitch class apart octaves.

    A note that matched elsewhere never counts (C4 and C5 sounding together), and each note is
    paired at most once, so the count does not depend on the order of the sources.
    """
    names = list(streams)
    free = {
        n: [
            e
            for e in streams[n]
            if not any(
                n in k["sources"]
                and k["midi"] == e["midi"]
                and abs(k["onset_s"] - e["onset_s"]) <= tol
                for k in kept
            )
        ]
        for n in names
    }
    count = 0
    for i, n1 in enumerate(names):
        for n2 in names[i + 1 :]:
            taken: set[int] = set()
            for a in free[n1]:
                for bi, b in enumerate(free[n2]):
                    if (
                        bi not in taken
                        and abs(b["onset_s"] - a["onset_s"]) <= tol
                        and b["midi"] != a["midi"]
                        and (b["midi"] - a["midi"]) % 12 == 0
                    ):
                        taken.add(bi)
                        count += 1
                        break
    return count


def range_report(scores: dict[str, float], max_spread: float = MAX_SPREAD) -> dict[str, Any]:
    """Range of per-source gap scores of one clip; ``unreliable`` when it exceeds ``max_spread``."""
    best = min(scores, key=scores.get)
    lo, hi = scores[best], max(scores.values())
    return {
        "scores": scores,
        "min": lo,
        "max": hi,
        "spread": round(hi - lo, 2),
        "best": best,
        "unreliable": hi - lo > max_spread,
    }


MIN_ORGAN_NOTE_S = 0.15  # ASSUMED: speech syllables measured 0.12 s median (Dettato on SuilmCpKeps)
RETRIGGER_GAP_S = 0.3  # EMPIRICAL: note_offsets.merge_retriggers, 525 notes to 96 on a B3 clip
SPEECH_MIN_NOTES = 10  # ASSUMED: a few stray voice notes are noise, a dozen is a talking clip
VOICE_TRACKS = ("voice", "vocals", "singing")


def gate_speech(
    events: Sequence[dict[str, Any]], kind: str, min_len: float = MIN_ORGAN_NOTE_S
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Drops speech from a note stream before consensus and replay.

    Notes on a ``VOICE_TRACKS`` track are dropped on every clip type; on organ clips notes shorter
    than ``min_len`` go too (a sustained organ has no 0.1 s notes). ``speech`` is true when at
    least ``SPEECH_MIN_NOTES`` voice notes were found. Drums go upstream (``dettato_events``).
    """
    kept: list[dict[str, Any]] = []
    voice = short = 0
    notes = [dict(e) for e in events]
    if kind == "organ":
        # A Leslie makes a transcriber re-trigger a held key in 0.1 s notes (Transkun: 383 of 393
        # notes of B3 Chords n Solo are under 0.15 s); join them before the length test so the
        # filter removes isolated blips and not the keys the player held.
        voiced = [e for e in notes if str(e.get("track", "")).lower() in VOICE_TRACKS]
        rest = [e for e in notes if e not in voiced]
        notes = voiced + note_offsets.merge_retriggers(rest, RETRIGGER_GAP_S)
    for e in notes:
        if str(e.get("track", "")).lower() in VOICE_TRACKS:
            voice += 1
        elif kind == "organ" and e["offset_s"] - e["onset_s"] < min_len:
            short += 1
        else:
            kept.append(e)
    return kept, {
        "dropped_voice": voice,
        "dropped_short": short,
        "speech": voice >= SPEECH_MIN_NOTES,
    }


def build_pack(
    clip: str,
    program: dict[str, Any],
    confirmed: Sequence[dict[str, Any]],
    streams: dict[str, list[dict[str, Any]]],
) -> dict[str, Any]:
    """The reference pack of one clip (JSON-serialisable, numbers only)."""
    kind = classify_program(program)
    intervals = key_intervals(confirmed)
    gated = {n: gate_speech(v, kind) for n, v in streams.items()}
    streams = {n: g[0] for n, g in gated.items()}
    speech = any(g[1]["speech"] for g in gated.values())
    cons = consensus(streams)
    flags: list[str] = []
    if speech:
        flags.append("speech: voice-track notes dropped, check the clip for talking")
    if kind == "arp":
        flags.append("arp: never score note F1")
        if not confirmed:
            flags.append("no confirmed keys: arp clip cannot replay held keys")
    if kind == "organ":
        flags.append("organ: merge re-triggers (--merge-gap 0.3), report the source range")
    if cons["octave_conflicts"]:
        flags.append(f"{cons['octave_conflicts']} octave conflicts between sources")
    return {
        "clip": clip,
        "type": kind,
        "replay": {"arp": "held_keys", "organ": "merged_notes", "key": "notes"}[kind],
        "key_intervals": intervals,
        "sources": {n: len(v) for n, v in streams.items()},
        "consensus_notes": len(cons["events"]),
        "octave_conflicts": cons["octave_conflicts"],
        "speech": speech,
        "gated": {n: g[1] for n, g in gated.items()},
        "flags": flags,
    }


def _load_events(path: str) -> list[dict[str, Any]]:
    return json.loads(Path(path).read_text(encoding="utf-8"))["events"]


def main(argv: Sequence[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("pack", help="Write the reference pack of a clip.")
    p.add_argument("--clip", required=True)
    p.add_argument("--program-json", required=True, help="`ns4 convert X.ns4p --to-json` output.")
    p.add_argument("--confirmed", help="Events JSON of video-confirmed notes (clip times).")
    p.add_argument("--stream", action="append", default=[], metavar="NAME=EVENTS.json")
    p.add_argument("--held-out", help="Also write the held-key replay stream here.")
    p.add_argument("--out", required=True)
    r = sub.add_parser("report", help="Range across sources from emu_vs_hw result JSONs.")
    r.add_argument("results", nargs="+", metavar="NAME=RESULT.json")
    r.add_argument("--max-spread", type=float, default=MAX_SPREAD)
    a = ap.parse_args(argv)
    if a.cmd == "pack":
        prog = json.loads(Path(a.program_json).read_text(encoding="utf-8"))
        conf = _load_events(a.confirmed) if a.confirmed else []
        streams = {s.split("=", 1)[0]: _load_events(s.split("=", 1)[1]) for s in a.stream}
        pack = build_pack(a.clip, prog, conf, streams)
        Path(a.out).write_text(json.dumps(pack, indent=1), encoding="utf-8")
        if a.held_out:
            doc = held_keys_stream(pack["key_intervals"])
            Path(a.held_out).write_text(json.dumps(doc), encoding="utf-8")
        print(json.dumps({k: pack[k] for k in ("clip", "type", "replay", "flags")}))
        return 0
    scores: dict[str, float] = {}
    for item in a.results:
        name, path = item.split("=", 1)
        doc = json.loads(Path(path).read_text(encoding="utf-8"))
        scores[name] = doc["segments"][0]["variants"][0]["score"]
    print(json.dumps(range_report(scores, a.max_spread)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
