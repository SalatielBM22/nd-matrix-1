#!/usr/bin/env python3
"""Dettato MIDI to ``ns4 render-patch --events`` streams.

Used by ``emu_vs_hw.py --events-from dettato:DIR``.

Dettato (``docs/research/dettato-trial.md``) writes one MIDI per clip with a track per instrument
and a drum track. This module reads such a file with the standard library only, keeps the track
name on every note, drops the drum track (hits are not keys) and re-bases times to the clip.

Dettato velocities are almost flat and high (median about 112 on the 14 trial clips), so a replay
at its own velocities is 7 to 13 dB louder than a Transkun replay. ``set_velocity`` offers
``keep``, ``uniform:N`` and ``quantile`` (rank-map onto a reference velocity list, for example the
Transkun notes of the same window).
"""

from __future__ import annotations

import json
import struct
from pathlib import Path
from typing import Any

import midi_events

MIN_NOTE_S = midi_events.MIN_NOTE_S
DRUM_CHANNEL = 9
SOURCE = "dettato-2.0.1"


def parse_midi_tracks(data: bytes) -> list[dict[str, Any]]:
    """Per-track ``{name, channel, program, is_drum, notes[(on_s, off_s, midi, vel)]}``.

    Tracks without notes are skipped. The tempo map is shared by all tracks (format 1).
    """
    if data[:4] != b"MThd":
        raise ValueError("not a standard MIDI file (no MThd)")
    _fmt, ntrks, division = struct.unpack(">HHH", data[8:14])
    if division & 0x8000:
        raise ValueError("SMPTE time division is not supported")
    pos = 8 + struct.unpack(">I", data[4:8])[0]
    chunks = []
    for _ in range(ntrks):
        size = struct.unpack(">I", data[pos + 4 : pos + 8])[0]
        chunks.append((pos + 8, pos + 8 + size))
        pos += 8 + size
    tempos = [
        (t, a[0])
        for s, e in chunks
        for t, k, a in midi_events.parse_track(data, s, e)
        if k == "tempo"
    ]
    to_s = midi_events.tick_seconds(tempos, division)
    return [t for t in (_one_track(data, s, e, to_s) for s, e in chunks) if t["notes"]]


def _one_track(data: bytes, pos: int, end: int, to_s: Any) -> dict[str, Any]:
    name, program, channel = "", None, None
    tick, status = 0, 0
    held: dict[int, tuple[float, int]] = {}
    notes: list[tuple[float, float, int, int]] = []
    while pos < end:
        delta, pos = midi_events.read_vlq(data, pos)
        tick += delta
        b = data[pos]
        if b == 0xFF:
            length, q = midi_events.read_vlq(data, pos + 2)
            if data[pos + 1] == 0x03:
                name = data[q : q + length].decode("utf-8", "replace")
            pos = q + length
            continue
        if b in (0xF0, 0xF7):
            length, pos = midi_events.read_vlq(data, pos + 1)
            pos += length
            continue
        if b & 0x80:
            status = b
            pos += 1
        high = status & 0xF0
        n_args = 1 if high in (0xC0, 0xD0) else 2
        args = data[pos : pos + n_args]
        pos += n_args
        if high == 0xC0:
            program = args[0]
        elif high == 0x90 and args[1] > 0:
            channel = status & 0x0F
            held[args[0]] = (to_s(tick), args[1])
        elif high in (0x80, 0x90) and args[0] in held:
            on, vel = held.pop(args[0])
            notes.append((on, max(to_s(tick), on + MIN_NOTE_S), args[0], vel))
    for m, (on, vel) in held.items():  # still held at the end of the track
        notes.append((on, on + MIN_NOTE_S, m, vel))
    return {
        "name": name,
        "channel": channel,
        "program": program,
        "is_drum": channel == DRUM_CHANNEL,
        "notes": sorted(notes),
    }


def clip_stream(
    data: bytes,
    offset_s: float = 0.0,
    keep_tracks: list[str] | None = None,
    drop_drums: bool = True,
) -> dict[str, Any]:
    """The ``--events`` document of one Dettato MIDI (times + ``offset_s``, ``track`` per note)."""
    events = []
    for tr in parse_midi_tracks(data):
        if tr["is_drum"] and drop_drums:
            continue
        if keep_tracks is not None and tr["name"] not in keep_tracks:
            continue
        for on, off, midi, vel in tr["notes"]:
            events.append(
                {
                    "midi": midi,
                    "onset_s": round(on + offset_s, 4),
                    "offset_s": round(off + offset_s, 4),
                    "velocity": vel,
                    "track": tr["name"],
                }
            )
    events.sort(key=lambda e: (e["onset_s"], e["midi"]))
    return {"source": SOURCE, "events": events, "pedal": []}


def set_velocity(
    doc: dict[str, Any], spec: str, ref_velocities: list[int] | None = None
) -> dict[str, Any]:
    """Copy of ``doc`` with velocities per ``spec``: ``keep``, ``uniform:N`` or ``quantile``.

    ``quantile`` gives the note of rank ``r`` of ``n`` the reference velocity at the same
    quantile; with no reference the velocities are kept.
    """
    events = [dict(e) for e in doc["events"]]
    if spec == "keep":
        pass
    elif spec.startswith("uniform:"):
        vel = int(spec.split(":", 1)[1])
        for e in events:
            e["velocity"] = vel
    elif spec == "quantile":
        ref = sorted(ref_velocities or [])
        if ref and events:
            order = sorted(range(len(events)), key=lambda i: (events[i]["velocity"], i))
            for rank, i in enumerate(order):
                q = rank / max(1, len(events) - 1)
                events[i]["velocity"] = ref[round(q * (len(ref) - 1))]
    else:
        raise ValueError(f"unknown velocity spec {spec!r} (keep, uniform:N, quantile)")
    return {**doc, "events": events}


def segment_events(
    directory: Path,
    seg: dict[str, Any],
    out: Path,
    merge_gap: float = 0.0,
    velocity: str = "keep",
    ref_velocities: list[int] | None = None,
) -> Path:
    """Writes ``directory/<clip>.mid`` as the replay stream of a segment (clip-relative times).

    ``<clip>`` is ``seg["clip"]`` or ``seg["id"]``. Dettato ran on the clip itself, so no
    offset is applied; notes starting after the segment end are dropped and offsets clipped.
    """
    clip = seg.get("clip", seg["id"])
    doc = clip_stream((directory / f"{clip}.mid").read_bytes())
    dur = float(seg["duration_s"])
    doc["events"] = [
        {**e, "offset_s": round(min(e["offset_s"], dur), 4)}
        for e in doc["events"]
        if e["onset_s"] < dur
    ]
    if merge_gap > 0:
        import note_offsets

        doc["events"] = note_offsets.merge_retriggers(doc["events"], merge_gap)
    doc = set_velocity(doc, velocity, ref_velocities)
    out.write_text(json.dumps(doc), encoding="utf-8")
    return out
