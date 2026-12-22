"""Tests of the organ-against-piano tool; no vendor audio, no ``ns4`` run."""

import json
from pathlib import Path

import numpy as np
import organ_piano_video_level as m
import pytest

DATA = Path(__file__).resolve().parents[2] / "docs" / "research" / "data"


def test_nord_name_hash_matches_the_rust_vectors():
    # `cbin/presets.rs` tests
    assert m.nord_name_hash("Astoria Grand Lrg 6.1") == 0x444E_BB81
    assert m.nord_name_hash("Ac Guitar Finger_ST Mart 4.1") == 0xA281_B28C


def test_truth_events_take_the_release_of_the_same_key():
    truth = {"notes": [{"midi": 60, "onset_s": 11.0}, {"midi": 64, "onset_s": 11.5}]}
    detected = [{"midi": 60, "onset_s": 11.05, "offset_s": 11.8}]
    events, missing = m.truth_events(truth, detected, clip_start=10.0)
    assert missing == 1
    assert events == [
        {"midi": 60, "onset_s": 1.0, "offset_s": 1.8},
        {"midi": 64, "onset_s": 1.5, "offset_s": 1.8},
    ]


def test_shift_events_cuts_to_the_clip_and_carries_the_pedal_in():
    notes = [{"midi": 60, "onset_s": t, "offset_s": t + 0.5} for t in (9.0, 10.5, 20.0)]
    pedal = [{"t": 8.0, "value": 127}, {"t": 11.0, "value": 0}]
    out = m.shift_events(notes, pedal, [10.0, 20.0])
    assert out["events"] == [{"midi": 60, "onset_s": 0.5, "offset_s": 1.0}]
    assert out["pedal"] == [{"t": 0.0, "value": 127}, {"t": 1.0, "value": 0}]


def test_with_velocity_sets_or_offsets_and_clamps():
    stream = {"events": [{"midi": 60, "velocity": 120}], "pedal": []}
    assert m.with_velocity(stream, 80, 0)["events"][0]["velocity"] == 80
    assert m.with_velocity(stream, None, 15)["events"][0]["velocity"] == 127
    assert m.with_velocity(stream, None, -200)["events"][0]["velocity"] == 1
    assert stream["events"][0]["velocity"] == 120


def test_transposed_moves_every_key_of_a_copy():
    stream = {"events": [{"midi": 60}, {"midi": 64}], "pedal": []}
    assert [e["midi"] for e in m.transposed(stream, -12)["events"]] == [48, 52]
    assert stream["events"][0]["midi"] == 60


def test_program_doc_enables_one_section_and_applies_edits():
    base = {"global": {"section_enable_i": 7}, "organ": {"model": "B3"}, "piano": {}}
    doc = m.program_doc(base, "organ", {"volume": 1}, {"organ.volume": 2})
    assert doc["global"]["section_enable_i"] == 4
    assert doc["organ"] == {"model": "B3", "volume": 2}
    assert base["organ"] == {"model": "B3"}


def test_window_edits_add_the_reference_of_a_dialled_sample():
    edits = m.window_edits({"set": {"a": 1}, "sample": "Astoria Grand Lrg 6.1", "category": "G"})
    assert edits == {
        "a": 1,
        "piano.layer_a.name_hash": 0x444E_BB81,
        "piano.layer_a.category": "G",
    }


def test_window_stream_reads_the_committed_truth():
    spec = json.loads((DATA / "organ_piano_video_level.json").read_text(encoding="utf-8"))
    for window in spec["windows"]:
        stream, missing = m.window_stream(window, DATA)
        assert missing == 0 and stream["events"]
        t1 = window["clip"][1] - window["clip"][0]
        assert all(0 <= e["onset_s"] < t1 for e in stream["events"])


def test_balance_is_organ_delta_minus_piano_delta():
    rows = [
        {"window": "o", "variant": "default", "delta_db": 4.0, "median_db": 3.0},
        {"window": "p", "variant": "default", "delta_db": 6.5, "median_db": 7.0},
    ]
    spec = {"pairs": {"organ": ["o"], "piano": ["p"], "variants": [["default", "default"]]}}
    out = m.balance(rows, m.expand_pairs(spec))
    assert out[0]["error_db"] == -2.5 and out[0]["error_median_db"] == -4.0
    assert m.balance(rows[:1], m.expand_pairs(spec)) == []


def test_committed_results_are_consistent():
    path = DATA / "organ_piano_video_level_results.json"
    result = json.loads(path.read_text(encoding="utf-8"))
    spec = json.loads((DATA / "organ_piano_video_level.json").read_text(encoding="utf-8"))
    assert result["balance"] == m.balance(result["windows"], m.expand_pairs(spec))


class FakeRenderer:
    """Stands in for ``ns4``: the native render is the video at half level."""

    def __init__(self, audio: np.ndarray):
        self.audio, self.streams = audio, []

    def entry_json(self, entry):
        return {"volume": 1}

    def program(self, name, doc):
        return Path(name)

    def render(self, name, program, stream, seconds, flags):
        self.streams.append(stream)
        return self.audio * 0.5


def test_measure_applies_the_variant_and_reports_the_delta():
    rng = np.random.default_rng(0)
    video = rng.normal(scale=0.1, size=(2 * m.SR, 2))
    renderer = FakeRenderer(video)
    window = {
        "id": "w",
        "section": "piano",
        "preset": "x.ns4n",
        "clip": [10.0, 12.0],
        "measure": [10.0, 12.0],
    }
    variant = {"label": "v", "velocity_offset": 10, "transpose": 1}
    base = {"global": {}, "piano": {}}
    stream = {"events": [{"midi": 60, "velocity": 50}], "pedal": []}
    row = m.measure(renderer, window, variant, base, video, stream)
    assert row["delta_db"] == pytest.approx(6.02)
    assert row["pitch_match"] == 1.0
    assert renderer.streams[0]["events"] == [{"midi": 61, "velocity": 60}]


def test_post_gain_of_a_variant_moves_only_the_level():
    rng = np.random.default_rng(0)
    video = rng.normal(scale=0.1, size=(2 * m.SR, 2))
    renderer = FakeRenderer(video)
    window = {
        "id": "w",
        "section": "piano",
        "preset": "x.ns4n",
        "clip": [10.0, 12.0],
        "measure": [10.0, 12.0],
    }
    stream = {"events": [{"midi": 60, "velocity": 50}], "pedal": []}
    base = {"global": {}, "piano": {}}
    plain = m.measure(renderer, window, {"label": "a"}, base, video, stream)
    boosted = m.measure(renderer, window, {"label": "b", "gain_db": 6.0206}, base, video, stream)
    assert boosted["delta_db"] == pytest.approx(plain["delta_db"] - 6.02, abs=0.01)
    assert boosted["shape_db"] == pytest.approx(plain["shape_db"], abs=0.01)
    assert boosted["crest_native_db"] == pytest.approx(plain["crest_native_db"], abs=0.01)


def test_fx1_variants_carry_the_smp_bus_words():
    spec = json.loads((DATA / "organ_piano_video_level.json").read_text(encoding="utf-8"))
    fx1 = [v for v in spec["variants"]["piano"] if v["label"].startswith("chain-fx1")]
    assert fx1
    for v in fx1:
        assert v["flags"] == ["--firmware-piano-chain"]
        assert v["gain_db"] == pytest.approx(20 * np.log10(1.14 * 2.5), abs=0.001)


def test_parser_requires_the_vendor_inputs():
    with pytest.raises(SystemExit):
        m.build_parser().parse_args([])
    args = m.build_parser().parse_args(["--video", "v", "--backup", "b", "--work", "w"])
    assert args.spec == str(m.DEFAULT_SPEC)
