"""``key_ds_heldout``: the frozen held-out truth and its committed score."""

import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import key_combine  # noqa: E402
import key_ds  # noqa: E402
import key_ds_eval  # noqa: E402
import key_ds_heldout  # noqa: E402

RESULTS = key_ds.DATA / "key_ds_heldout_results.json"
SEEN = {"zhdWGoWux1w", "9OQdETpuIE8", "hR31DQrxfT4", "SuilmCpKeps"}


def test_committed_heldout_truth_is_consistent():
    windows = key_ds_heldout.load_windows()
    assert len(windows) == 6 and sum(len(w.truth.notes) for w in windows) == 125
    assert not {w.video for w in windows} & SEEN
    assert {w.sound for w in windows} == {"layered", "synth"}
    for w in windows:
        t = w.truth
        keys = [(n.midi, n.onset_s) for n in t.notes]
        assert len(keys) == len(set(keys)), w.id
        assert all(t.start_s <= n.onset_s <= t.end_s for n in t.notes), w.id
        assert all(t.midi_lo <= n.midi <= t.midi_hi for n in t.notes), w.id
        assert not any(b.holds(n.midi, n.onset_s) for b in w.ignore for n in t.notes), w.id


def test_training_windows_are_the_four_development_videos():
    train = key_ds_heldout.training_windows(key_ds_heldout.load_windows())
    assert {w.video for w in train} == SEEN
    with pytest.raises(ValueError, match="held-out video"):
        key_ds_heldout.training_windows(train[:1])


def test_heldout_combiner_is_trained_without_the_heldout_video():
    held = key_ds_heldout.load_windows()
    train = key_ds_heldout.training_windows(held)
    sources = [key_ds_eval.load_sources(w, key_ds.STORE) for w in [*train, *held]]
    _events, models = key_combine.leave_one_video_out(sources, "all")
    alone = key_combine.train(sources[: len(train)], key_combine.SOURCES, key_combine.FEATURES)
    model = models[held[0].video]
    assert model.threshold == pytest.approx(alone.threshold)
    assert model.weights == pytest.approx(alone.weights)
    assert model.lags == pytest.approx(alone.lags)


def test_report_reproduces_the_committed_heldout_results():
    saved = json.loads(RESULTS.read_text(encoding="utf-8"))
    rep = json.loads(json.dumps(key_ds_heldout.report()))
    assert rep["windows"] == saved["windows"]
    assert rep["causes"] == saved["causes"]
    assert rep["picture_free_check"] == saved["picture_free_check"]
    assert rep["front_fit"] == saved["front_fit"]
    assert rep["detectors"].keys() == saved["detectors"].keys()
    for name, groups in saved["detectors"].items():
        assert rep["detectors"][name].keys() == groups.keys()
        for group, tols in groups.items():
            for tol, row in tols.items():
                got = rep["detectors"][name][group][tol]
                for k in ("tp", "events", "truth"):
                    assert got[k] == row[k], (name, group, tol, k)
    assert rep["detectors"]["audio"]["all"]["tol0"]["truth"] == 125


def test_main_runs_each_command_on_the_heldout_windows(tmp_path, monkeypatch, capsys):
    seen = []
    ids = lambda windows: [w.id for w in windows]  # noqa: E731
    monkeypatch.setattr(key_ds, "dump", lambda w, store: seen.append(("dump", ids(w), store)))
    monkeypatch.setattr(
        key_ds_eval, "extract", lambda w, s, store: seen.append(("extract", ids(w), s))
    )
    assert key_ds_heldout.main(["dump", "--store", str(tmp_path)]) == 0
    assert key_ds_heldout.main(["extract"]) == 0
    held = ids(key_ds_heldout.load_windows())
    assert seen == [("dump", held, tmp_path), ("extract", held, {})]

    fake = {"windows": {"h": {"sound": "synth"}}}
    monkeypatch.setattr(key_ds_heldout, "report", lambda store: fake)
    monkeypatch.setattr(key_ds_eval, "format_report", lambda rep, groups: " ".join(groups))
    out = tmp_path / "r.json"
    assert key_ds_heldout.main(["report", "--json", str(out)]) == 0
    assert json.loads(out.read_text()) == fake and "all synth" in capsys.readouterr().out
