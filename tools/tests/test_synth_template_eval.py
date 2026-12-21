"""Tests for tools/synth_template_eval.py and tools/synth_template_control.py."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import synth_template_control as ctl  # noqa: E402
import synth_template_eval as se  # noqa: E402


def n(midi: int, on: float) -> dict:
    return {"midi": midi, "onset_s": on, "offset_s": on + 0.5}


def test_confirmed_media_time_keeps_only_confirmed_and_adds_the_clip_start():
    doc = {
        "events": [
            {**n(60, 1.0), "confirmed": True, "velocity": 90, "snr_db": 12, "support": 0.4},
            {**n(62, 2.0), "confirmed": False},
        ]
    }
    out = se.confirmed_media_time(doc, 290.0)
    assert len(out["events"]) == 1 and out["pedal"] == []
    e = out["events"][0]
    assert e["onset_s"] == 291.0 and e["offset_s"] == 291.5 and "support" not in e


def test_shift_keys_gives_sounding_pitch():
    assert [e["midi"] for e in se.shift_keys([n(72, 0.0)], -12)] == [60]


def test_source_scores_adds_union_and_intersection_of_template_and_transkun():
    truth = [n(60, 1.0), n(64, 2.0)]
    out = se.source_scores(truth, {"template": [n(60, 1.0)], "transkun": [n(60, 1.02), n(64, 2.0)]})
    assert set(out) == {"template", "transkun", "intersection", "union"}
    assert out["intersection"]["n_est"] == 1 and out["union"]["n_est"] == 2
    assert out["union"]["pitch_50ms"]["recall"] == 1.0
    only = se.source_scores(truth, {"transkun": [n(60, 1.0)]})
    assert set(only) == {"transkun"}


def test_onset_bias_is_the_median_signed_error_of_same_pitch_notes():
    truth = [n(60, 1.0), n(62, 2.0), n(64, 3.0)]
    est = [n(60, 1.05), n(62, 2.03), n(64, 3.5)]
    assert se.onset_bias_ms(truth, est) == 40.0  # the 0.5 s miss is ignored, median of 50 and 30
    assert se.onset_bias_ms(truth, []) is None


def test_f1_differences_is_a_paired_bootstrap_over_clips():
    def row(f1):
        return {"scores": {"a": {"pitch_100ms": {"f1": f1}}, "b": {"pitch_100ms": {"f1": 0.2}}}}

    res = {"c1": row(0.1), "c2": row(0.15), "c3": row(0.05)}
    d = se.f1_differences(res, ["c1", "c2", "c3"], "a", "b", "pitch_100ms")
    assert d["n"] == 3 and d["mean"] == pytest.approx(-0.1) and d["hi"] < 0


def test_hw_path_reads_segment_or_file():
    w, c = Path("W"), Path("C")
    assert se.hw_path({"hw": {"segment": "s1"}}, w, c) == w / "s1" / "hw.wav"
    assert se.hw_path({"hw": {"file": "x.wav"}}, w, c) == c / "x.wav"


def test_spec_clips_are_well_formed_and_have_their_truth_files():
    spec = json.loads(se.SPEC.read_text(encoding="utf-8"))
    roles = [c["role"] for c in spec["clips"]]
    assert roles.count("tuning") == 1 and roles.count("headline") == 4
    for c in spec["clips"]:
        doc = json.loads((se.DATA / c["truth"]).read_text(encoding="utf-8"))
        win = [e for e in doc["events"] if c["at_s"] <= e["onset_s"] < c["at_s"] + c["duration_s"]]
        assert len(win) == len(doc["events"]) > 50
        assert (se.DATA / f"piano_events_{c['video']}.json").exists()


def test_known_keys_undo_the_octave_shift_and_drop_out_of_range():
    truth = [n(60, 1.0), n(30, 2.0), n(110, 3.0)]
    keys = ctl.known_keys(truth, -12, 24, 108)
    assert [k["midi"] for k in keys] == [72, 42] and all(k["velocity"] == 88 for k in keys)
