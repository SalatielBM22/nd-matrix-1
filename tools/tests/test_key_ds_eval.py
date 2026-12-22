"""``key_ds_eval``: extraction steps and the report over the committed derived data."""

import json
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import audio_notes  # noqa: E402
import key_ds  # noqa: E402
import key_ds_eval  # noqa: E402
import key_vision  # noqa: E402

RESULTS = key_ds.DATA / "key_ds_results.json"


def test_slice_stream_keeps_the_span_and_fields(tmp_path):
    stream = tmp_path / "s.json"
    events = [
        {"midi": 60, "onset_s": t, "offset_s": t + 1.00049, "velocity": 70, "x": 1}
        for t in (1.0, 2.0, 3.0)
    ]
    stream.write_text(json.dumps({"events": events}), encoding="utf-8")
    out = key_ds_eval.slice_stream(stream, 1.5, 3.0)
    assert [e["onset_s"] for e in out] == [2.0, 3.0]
    assert out[0] == {"midi": 60, "onset_s": 2.0, "offset_s": 3.0, "velocity": 70}


def test_front_fit_uses_two_rows_when_both_fit(monkeypatch):
    w = key_ds.load_windows()[0]
    monkeypatch.setattr(key_ds_eval.key_calibrate, "fit_front_gaps", lambda *a: (1.0, 4.0, 0.5))
    fit = key_ds_eval.front_fit(w, np.zeros((100, 400)))
    assert fit["rms_px"] == 0.5 and fit["front_warp"][1:3] == [1.0, 0.01]
    geo = key_ds_eval.corrected(w.geometry, fit)
    assert geo.front_warp == tuple(fit["front_warp"])


def test_front_fit_falls_back_to_one_row(monkeypatch):
    w = key_ds.load_windows()[0]
    answers = iter([(1.0, 2.0, 0.7), None])
    monkeypatch.setattr(key_ds_eval.key_calibrate, "fit_front_gaps", lambda *a: next(answers))
    fit = key_ds_eval.front_fit(w, np.zeros((100, 400)))
    assert fit == {"front_affine": [1.0, 0.005], "front_warp": None, "rms_px": 0.7}
    assert key_ds_eval.corrected(w.geometry, fit).front_warp is None


def test_extract_writes_the_derived_files(tmp_path, monkeypatch):
    w = key_ds.load_windows()[0]

    class Context:
        media = Path("clip.mkv")

        def __init__(self, window):
            pass

        def audio_events(self):
            return [audio_notes.NoteEvent(60, 11.0, 11.5, 1.0)]

    stream = tmp_path / "tk.json"
    stream.write_text(json.dumps({"events": []}), encoding="utf-8")
    frame = np.zeros((20, 40, 3), dtype=np.uint8)
    monkeypatch.setattr(key_ds_eval.key_eval, "WindowContext", Context)
    monkeypatch.setattr(
        key_ds_eval.key_edge,
        "read_band",
        lambda *a: ([0.0], np.zeros((1, 8)), np.zeros((1, 8))),
    )
    monkeypatch.setattr(key_ds_eval.key_edge, "propose", lambda *a: [{"midi": 60}])
    monkeypatch.setattr(key_ds_eval.key_frames, "iter_frames", lambda *a: iter([(0.0, frame)]))
    monkeypatch.setattr(key_ds_eval.key_calibrate, "calibrate", lambda *a: None)
    monkeypatch.setattr(
        key_ds_eval.key_eval,
        "variant_baseline",
        lambda ctx, legacy: [{"midi": 60, "confirmed": legacy}],
    )
    key_ds_eval.extract([w], {w.video: stream}, tmp_path)
    skin = key_ds.read(w.id, "skin", tmp_path)
    assert skin == {"default": [{"midi": 60, "confirmed": True}], "geometry": []}
    assert key_ds.read(w.id, "audio", tmp_path)[0]["midi"] == 60
    assert key_ds.read(w.id, "transkun", tmp_path) == []
    assert key_ds.read(w.id, "edge", tmp_path) == [{"midi": 60}]
    assert key_ds.read(w.id, "front", tmp_path)["auto_calibration"] is None


def test_confirm_needs_a_fingertip_near_the_note():
    times = [round(1.0 + i / 30, 3) for i in range(30)]
    events = [{"midi": 60, "onset_s": 1.5, "offset_s": 2.0}]
    assert key_ds_eval.confirm(events, times, [{61}] * 30)[0]["confirmed"]
    assert not key_ds_eval.confirm(events, times, [{70}] * 30)[0]["confirmed"]


def test_audio_check_counts_heard_labels_and_unlabelled_events():
    w = key_ds.load_windows()[0]
    note = w.truth.notes[0]
    heard = {"midi": note.midi, "onset_s": note.onset_s + key_ds_eval.TRANSKUN_LAG_S}
    extra = {"midi": 108, "onset_s": w.truth.start_s + 1.0}
    src = key_ds_eval.key_combine.Sources(
        w, [heard, extra], [], [{"midi": note.midi, "onset_s": note.onset_s}], [], []
    )
    assert key_ds_eval.audio_check([src]) == {
        w.sound: {
            "labels": len(w.truth.notes),
            "transkun": 2,
            "labels_heard": 1,
            "heard_edge": 1,
            "unlabelled": 1,
            "unlabelled_edge": 0,
        }
    }


def test_report_reproduces_the_committed_results():
    saved = json.loads(RESULTS.read_text(encoding="utf-8"))
    rep = json.loads(json.dumps(key_ds_eval.report(key_ds.load_windows())))
    assert rep["windows"] == saved["windows"]
    assert rep["causes"] == saved["causes"]
    assert rep["picture_free_check"] == saved["picture_free_check"]
    assert rep["front_fit"] == saved["front_fit"]
    for name, groups in saved["detectors"].items():
        for group, tols in groups.items():
            for tol, row in tols.items():
                got = rep["detectors"][name][group][tol]
                # the combiner is a float fit: allow a candidate at its threshold to differ
                slack = 2 if name.startswith("combined") else 0
                for k in ("tp", "events", "truth"):
                    assert abs(got[k] - row[k]) <= slack, (name, group, tol, k)
    text = key_ds_eval.format_report(rep)
    assert "combined_all" in text and "causes transkun_preset_tol0" in text


def test_main_report_writes_json(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(key_ds_eval, "report", lambda *a: {"x": 1})
    monkeypatch.setattr(key_ds_eval, "format_report", lambda rep: "table")
    out = tmp_path / "r.json"
    assert key_ds_eval.main(["report", "--json", str(out)]) == 0
    assert json.loads(out.read_text()) == {"x": 1} and "table" in capsys.readouterr().out
    seen = []
    monkeypatch.setattr(key_ds_eval, "extract", lambda w, s, store: seen.append(s))
    assert key_ds_eval.main(["extract", "--transkun", "vid=a=b.json"]) == 0
    assert seen == [{"vid": Path("a=b.json")}]
    assert key_ds_eval.PRESET in key_vision.GEOMETRIES
