"""Tests for tools/clip_prep.py (reference packs and the per-clip source range)."""

from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import clip_prep as cp  # noqa: E402


def program(sec=1, arp=False, organ=False):
    layer = {"arp_enabled": arp, "arp_bpm": 120.0, "pattern": {"enabled": False, "steps": 8}}
    return {
        "global": {"section_enable_i": sec | (4 if organ else 0), "section_enable_ii": 0},
        "synth": {"layer_a": layer, "layer_b": dict(layer), "layer_c": dict(layer)},
    }


def test_classify_arp_needs_synth_section_and_arp_layer():
    assert cp.classify_program(program(sec=1, arp=True)) == "arp"
    assert cp.classify_program(program(sec=2, arp=True)) == "key"  # piano only: arp inaudible


def test_classify_pattern_counts_as_arp():
    p = program(sec=1)
    p["synth"]["layer_c"]["pattern"]["enabled"] = True
    assert cp.classify_program(p) == "arp"


def test_classify_organ_only_is_organ_and_default_key():
    assert cp.classify_program(program(sec=0, organ=True)) == "organ"
    assert cp.classify_program(program(sec=2)) == "key"
    assert cp.classify_program(program(sec=1, organ=True)) == "key"  # organ and synth: mixed


def ev(midi, on, off=None, vel=80):
    return {"midi": midi, "onset_s": on, "offset_s": off if off else on + 0.3, "velocity": vel}


def test_key_intervals_split_on_set_changes():
    notes = [ev(60, 0.0, 2.0), ev(64, 1.0, 3.0)]
    ivs = cp.key_intervals(notes)
    assert [(i["start"], i["end"], i["keys"]) for i in ivs] == [
        (0.0, 1.0, [60]),
        (1.0, 2.0, [60, 64]),
        (2.0, 3.0, [64]),
    ]


def test_consensus_keeps_notes_two_sources_share():
    a = [ev(60, 1.0), ev(62, 2.0)]
    b = [ev(60, 1.03), ev(65, 3.0)]
    out = cp.consensus({"tk": a, "dt": b}, tol=0.05, min_sources=2)
    assert [(e["midi"], sorted(e["sources"])) for e in out["events"]] == [(60, ["dt", "tk"])]
    assert out["events"][0]["onset_s"] == 1.0  # first source's time, median velocity


def test_consensus_flags_octave_conflict_but_does_not_keep_it():
    out = cp.consensus({"tk": [ev(60, 1.0)], "dt": [ev(72, 1.01)]}, tol=0.05, min_sources=2)
    assert out["events"] == [] and out["octave_conflicts"] == 1


def test_range_report_flags_wide_spread():
    r = cp.range_report({"transkun": 8.44, "dettato": 1.40, "uniform": 5.0}, max_spread=3.0)
    assert r["min"] == 1.40 and r["max"] == 8.44 and r["spread"] == 7.04
    assert r["unreliable"] and r["best"] == "dettato"
    ok = cp.range_report({"transkun": 2.0, "dettato": 2.5}, max_spread=3.0)
    assert not ok["unreliable"]


def test_build_pack_orders_type_flags_and_counts():
    pack = cp.build_pack(
        "zq_x",
        program(sec=1, arp=True),
        confirmed=[ev(60, 0.0, 2.0)],
        streams={"tk": [ev(60, 0.0)], "dt": [ev(60, 0.01)]},
    )
    assert pack["type"] == "arp" and pack["replay"] == "held_keys"
    assert pack["key_intervals"][0]["keys"] == [60]
    assert pack["consensus_notes"] == 1 and "arp: never score note F1" in pack["flags"]
    json.dumps(pack)


def test_build_pack_without_confirmed_arp_flags_missing_keys():
    pack = cp.build_pack("zq_x", program(sec=1, arp=True), confirmed=[], streams={})
    assert "no confirmed keys: arp clip cannot replay held keys" in pack["flags"]


def test_held_keys_stream_merges_runs_and_splits_gaps():
    ivs = [
        {"start": 0.0, "end": 1.0, "keys": [60]},
        {"start": 1.0, "end": 2.0, "keys": [60, 64]},
        {"start": 3.0, "end": 4.0, "keys": [60]},
    ]
    doc = cp.held_keys_stream(ivs, velocity=77)
    assert [(e["midi"], e["onset_s"], e["offset_s"], e["velocity"]) for e in doc["events"]] == [
        (60, 0.0, 2.0, 77),
        (64, 1.0, 2.0, 77),
        (60, 3.0, 4.0, 77),
    ]


def test_cli_pack_and_report(tmp_path, capsys):
    prog = tmp_path / "p.json"
    prog.write_text(json.dumps(program(sec=1, arp=True)))
    conf = tmp_path / "c.json"
    conf.write_text(json.dumps({"events": [ev(60, 0.0, 2.0)]}))
    out = tmp_path / "pack.json"
    held = tmp_path / "held.json"
    rc = cp.main(
        [
            "pack",
            "--clip",
            "z",
            "--program-json",
            str(prog),
            "--confirmed",
            str(conf),
            "--held-out",
            str(held),
            "--out",
            str(out),
        ]
    )
    assert rc == 0 and json.loads(out.read_text())["type"] == "arp"
    assert json.loads(held.read_text())["events"][0]["offset_s"] == 2.0
    for n, s in (("a", 1.0), ("b", 9.0)):
        (tmp_path / f"{n}.json").write_text(
            json.dumps({"segments": [{"variants": [{"score": s}]}]})
        )
    cp.main(["report", f"a={tmp_path / 'a.json'}", f"b={tmp_path / 'b.json'}"])
    assert json.loads(capsys.readouterr().out.splitlines()[-1])["unreliable"] is True


def test_octave_conflict_ignores_notes_that_matched_elsewhere():
    """C4 and C5 sound together in `a`; `b` has only C5, which matches: no conflict."""
    out = cp.consensus({"a": [ev(60, 1.0), ev(72, 1.0)], "b": [ev(72, 1.01)]}, tol=0.05)
    assert [e["midi"] for e in out["events"]] == [72] and out["octave_conflicts"] == 0


def test_octave_conflict_counts_each_unmatched_pair_once():
    a = [ev(60, 1.0), ev(62, 2.0)]
    b = [ev(72, 1.0), ev(50, 2.0)]
    assert cp.consensus({"a": a, "b": b}, tol=0.05)["octave_conflicts"] == 2


def speech_notes(n=12):
    return [{**ev(48, 0.5 * i), "offset_s": 0.5 * i + 0.1, "track": "voice"} for i in range(n)]


def test_gate_speech_drops_voice_track_and_flags_speech():
    held = {**ev(60, 0.0, 5.0), "track": "organ"}
    kept, rep = cp.gate_speech(speech_notes() + [held], "organ")
    assert kept == [held] and rep["speech"] and rep["dropped_voice"] == 12


def test_gate_speech_drops_short_notes_only_on_organ_clips():
    short = {**ev(60, 0.0), "offset_s": 0.1}
    assert cp.gate_speech([short], "organ")[0] == []
    assert cp.gate_speech([short], "key")[0] == [short]
    assert cp.gate_speech([short], "organ")[1]["dropped_short"] == 1


def test_gate_speech_few_voice_notes_do_not_flag():
    assert not cp.gate_speech(speech_notes(3), "key")[1]["speech"]


def test_build_pack_gates_streams_and_flags_speech():
    pack = cp.build_pack("ds", program(sec=1, organ=True), [], {"dt": speech_notes()})
    assert pack["speech"] and pack["sources"] == {"dt": 0}
    assert any(f.startswith("speech") for f in pack["flags"])


def test_gate_speech_keeps_a_leslie_retriggered_organ_key():
    """Transkun re-triggers a held B3 key every 0.12 s; the key is one note, not speech."""
    held = [{**ev(60, 0.2 * i), "offset_s": 0.2 * i + 0.1, "track": "organ"} for i in range(10)]
    kept, rep = cp.gate_speech(held, "organ")
    assert len(kept) == 1 and kept[0]["onset_s"] == 0.0 and kept[0]["offset_s"] > 1.5
    assert rep["dropped_short"] == 0


def test_gate_speech_still_drops_isolated_short_organ_blips():
    blips = [{**ev(48, 3.0 * i), "offset_s": 3.0 * i + 0.1} for i in range(4)]
    kept, rep = cp.gate_speech(blips, "organ")
    assert kept == [] and rep["dropped_short"] == 4
