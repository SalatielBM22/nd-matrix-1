"""Tests for tools/dettato_events.py (Dettato MIDI to ``--events`` streams)."""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import dettato_events as de  # noqa: E402
import emu_events  # noqa: E402

DIV = 480  # ticks per quarter; 120 bpm (default tempo) -> 960 ticks per second


def vlq(n: int) -> bytes:
    out = [n & 0x7F]
    n >>= 7
    while n:
        out.append((n & 0x7F) | 0x80)
        n >>= 7
    return bytes(reversed(out))


def track(name: str, channel: int, notes: list[tuple[float, float, int, int]]) -> bytes:
    rows = []
    for on, off, m, v in notes:
        rows.append((round(on * 960), 0x90 | channel, m, v))
        rows.append((round(off * 960), 0x80 | channel, m, 0))
    rows.sort(key=lambda r: (r[0], r[1] & 0xF0))
    body = b"\x00\xff\x03" + vlq(len(name)) + name.encode()
    prev = 0
    for tick, status, a, b in rows:
        body += vlq(tick - prev) + bytes([status, a, b])
        prev = tick
    body += b"\x00\xff\x2f\x00"
    return b"MTrk" + struct.pack(">I", len(body)) + body


def smf(tracks: list[bytes]) -> bytes:
    return b"MThd" + struct.pack(">IHHH", 6, 1, len(tracks), DIV) + b"".join(tracks)


MIDI = smf(
    [
        track("organ", 0, [(1.0, 2.0, 60, 100), (3.0, 3.5, 64, 110)]),
        track("electric piano", 1, [(1.5, 2.5, 72, 90)]),
        track("Drums", 9, [(1.0, 1.1, 36, 120)]),
    ]
)


def test_parse_tracks_names_channels_and_drums():
    tr = de.parse_midi_tracks(MIDI)
    assert [(t["name"], t["is_drum"], len(t["notes"])) for t in tr] == [
        ("organ", False, 2),
        ("electric piano", False, 1),
        ("Drums", True, 1),
    ]
    assert tr[0]["notes"][0] == (1.0, 2.0, 60, 100)


def test_clip_stream_drops_drums_shifts_and_labels():
    doc = de.clip_stream(MIDI, offset_s=10.0)
    assert [(e["midi"], e["onset_s"], e["track"]) for e in doc["events"]] == [
        (60, 11.0, "organ"),
        (72, 11.5, "electric piano"),
        (64, 13.0, "organ"),
    ]
    assert doc["pedal"] == [] and doc["source"].startswith("dettato")


def test_clip_stream_keep_tracks_and_keep_drums():
    only = de.clip_stream(MIDI, keep_tracks=["organ"])
    assert {e["track"] for e in only["events"]} == {"organ"}
    assert any(e["midi"] == 36 for e in de.clip_stream(MIDI, drop_drums=False)["events"])


def test_set_velocity_uniform_and_keep():
    doc = de.clip_stream(MIDI)
    assert [e["velocity"] for e in de.set_velocity(doc, "keep")["events"]] == [100, 90, 110]
    uni = de.set_velocity(doc, "uniform:88")
    assert {e["velocity"] for e in uni["events"]} == {88}
    assert doc["events"][0]["velocity"] == 100  # input untouched


def test_set_velocity_quantile_maps_rank_onto_reference():
    doc = de.clip_stream(MIDI)  # velocities 100, 90, 110 -> ranks 1, 0, 2
    out = de.set_velocity(doc, "quantile", ref_velocities=[30, 50, 70])
    assert [e["velocity"] for e in out["events"]] == [50, 30, 70]


def test_set_velocity_quantile_without_reference_keeps_velocities():
    doc = de.clip_stream(MIDI)
    assert de.set_velocity(doc, "quantile", ref_velocities=[]) == doc


def test_set_velocity_rejects_unknown_spec():
    try:
        de.set_velocity(de.clip_stream(MIDI), "loud")
    except ValueError:
        return
    raise AssertionError("expected ValueError")


def test_segment_events_from_dir(tmp_path):
    d = tmp_path / "out"
    d.mkdir()
    (d / "zq_x.mid").write_bytes(MIDI)
    seg = {"id": "zq_x", "at_s": 20.0, "duration_s": 3.2}
    out = de.segment_events(d, seg, tmp_path / "ev.json", velocity="uniform:80")
    doc = json.loads(out.read_text())
    # clip-relative times are kept (no offset), the note at 3.0 s fits, 3.5 s is clipped
    assert [e["onset_s"] for e in doc["events"]] == [1.0, 1.5, 3.0]
    assert doc["events"][-1]["offset_s"] == 3.2
    assert {e["velocity"] for e in doc["events"]} == {80}


def test_segment_events_uses_clip_key_for_shared_windows(tmp_path):
    (tmp_path / "zq_b.mid").write_bytes(MIDI)
    seg = {"id": "zq_b_layers", "clip": "zq_b", "at_s": 0.0, "duration_s": 5.0}
    out = de.segment_events(tmp_path, seg, tmp_path / "ev.json")
    assert len(json.loads(out.read_text())["events"]) == 3


def test_emu_events_dispatches_dettato_prefix(tmp_path):
    (tmp_path / "zq_x.mid").write_bytes(MIDI)
    seg = {"id": "zq_x", "at_s": 0.0, "duration_s": 5.0}
    out = emu_events.segment_stream(
        f"dettato:{tmp_path}", "vid", seg, tmp_path / "e.json", 0.0, "uniform:70"
    )
    assert {e["velocity"] for e in json.loads(out.read_text())["events"]} == {70}


def test_emu_events_dispatch_transkun_slices_stream(tmp_path, monkeypatch):
    stream = tmp_path / "s.json"
    stream.write_text(
        json.dumps({"events": [{"midi": 60, "onset_s": 12.0, "offset_s": 13.0, "velocity": 50}]})
    )
    seg = {"id": "a", "at_s": 11.0, "duration_s": 5.0}
    out = emu_events.segment_stream(str(stream), "vid", seg, tmp_path / "e.json", 0.0, None)
    assert json.loads(out.read_text())["events"][0]["onset_s"] == 1.0
