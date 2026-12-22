"""``key_combine``: candidate merging, features, the fit and leave-one-video-out."""

import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import key_combine  # noqa: E402
import key_ds  # noqa: E402
import key_truth  # noqa: E402


def sources(video: str, **over) -> key_combine.Sources:
    """Six notes each seen by all sources with a fingertip, plus six false edge proposals."""
    notes = [(60 + 2 * i, 11.0 + i) for i in range(6)]
    truth = key_truth.TruthWindow(
        video,
        video,
        10.0,
        20.0,
        21,
        108,
        "ha88_overhead",
        tuple(key_truth.TruthNote(m, t) for m, t in notes),
    )
    window = key_ds.DsWindow(truth, "dev", (), 0.0, 100.0, {}, (3840, 2160))
    edge = [{"midi": m, "onset_s": t, "ratio": 3.0, "skin": 0.0} for m, t in notes]
    edge += [{"midi": m + 7, "onset_s": t + 0.4, "ratio": 1.1, "skin": 0.5} for m, t in notes]
    times = [round(10.0 + i / 30, 3) for i in range(300)]
    cands = [{m for m, t0 in notes if abs(t - t0) <= 0.3} for t in times]
    fields = {
        "transkun": [{"midi": m, "onset_s": t + 0.06, "velocity": 64} for m, t in notes],
        "audio": [{"midi": m, "onset_s": t + 0.03, "strength": 1.0 + m} for m, t in notes],
        "edge": edge,
        "times": times,
        "cands": cands,
        **over,
    }
    return key_combine.Sources(window, **fields)


def test_merge_joins_close_events_of_one_pitch_across_sources():
    src = sources(
        "a",
        transkun=[{"midi": 60, "onset_s": 11.06}, {"midi": 60, "onset_s": 11.1}],
        audio=[{"midi": 60, "onset_s": 11.02}, {"midi": 61, "onset_s": 11.02}],
        edge=[],
    )
    merged = key_combine.merge(src, key_combine.SOURCES)
    assert [(c["midi"], sorted(set(c) - {"midi", "anchor"})) for c in merged] == [
        (60, ["audio", "transkun"]),
        (60, ["transkun"]),
        (61, ["audio"]),
    ]
    assert key_combine.merge(src, ("edge",)) == []


def test_onset_prefers_the_picture_and_subtracts_the_audio_lag():
    both = {"edge": {"onset_s": 5.0}, "transkun": {"onset_s": 5.07}}
    assert key_combine.onset_of(both, {"transkun": 0.06}) == 5.0
    lone = {"transkun": {"onset_s": 5.07}}
    assert abs(key_combine.onset_of(lone, {"transkun": 0.06}) - 5.01) < 1e-9


def test_lag_is_the_median_error_of_matched_events():
    assert abs(key_combine.lag([sources("a")], "transkun") - 0.06) < 1e-9
    assert key_combine.lag([sources("a", audio=[])], "audio") == 0.0


def test_tip_features():
    src = sources("a", times=[11.0, 11.1, 12.0], cands=[{60}, {61}, {60}])
    assert key_combine.tip_features(src, 60, 11.05) == (0.5, 1.0, 0.0)
    assert key_combine.tip_features(src, 70, 11.05) == (0.0, 0.0, 1.0)
    assert key_combine.tip_features(src, 60, 50.0) == (0.0, 0.0, 1.0)


def test_candidates_carry_every_feature():
    cands = key_combine.candidates(sources("a"), key_combine.SOURCES, {"transkun": 0.06})
    assert len(cands) == 12
    first = cands[0]["features"]
    assert set(first) == set(key_combine.FEATURES)
    assert (first["transkun"], first["edge"], first["tip_exact"]) == (1.0, 1.0, 1.0)
    assert first["audio_rank"] == 1 / 6 and first["black"] == 0.0


def test_labels_follow_the_scorer():
    src = sources("a")
    cands = key_combine.candidates(src, ("edge",), {})
    hits = [hit for _c, hit in key_combine.labels(src.window, cands)]
    assert sum(hits) == 6 and len(hits) == 12


def test_fit_separates_and_best_threshold_counts_unreachable_notes():
    x = np.column_stack([np.ones(6), [-2.0, -1.5, -1.0, 1.0, 1.5, 2.0]])
    w = key_combine.fit(x, np.array([0, 0, 0, 1, 1, 1], dtype=float))
    assert w[1] > 1.0 and abs(w[0]) < 1e-6
    p = np.array([0.9, 0.8, 0.3, 0.2])
    y = np.array([1.0, 0.0, 1.0, 0.0])
    assert key_combine.best_threshold(p, y, truth=2) == 0.3
    assert key_combine.best_threshold(p, y, truth=20) == 0.3


def test_best_threshold_only_takes_cuts_a_threshold_can_make():
    # cutting after the second item would score F1 1.0, but the four 0.5s pass or fail together
    p = np.array([0.5, 0.9, 0.5, 0.5, 0.5])
    y = np.array([1.0, 1.0, 0.0, 0.0, 0.0])
    assert key_combine.best_threshold(p, y, truth=2) == 0.9


def test_probabilities_are_rounded_so_ties_do_not_depend_on_the_platform():
    names = ("edge",)
    model = key_combine.Model(names, np.zeros(1), np.ones(1), np.array([0.1, 0.2]), 0.5, {})
    one = [{"features": {"edge": 1.0}}, {"features": {"edge": 1.0 + 1e-13}}]
    p = model.probability(one)
    assert p[0] == p[1] == round(float(p[0]), key_combine.P_DECIMALS)


def test_train_apply_and_leave_one_video_out():
    windows = [sources(v) for v in ("a", "b", "c")]
    model = key_combine.train(windows, key_combine.SOURCES, key_combine.FEATURES)
    assert abs(model.lags["transkun"] - 0.06) < 1e-9
    assert model.probability([]).shape == (0,)
    out = key_combine.apply(model, sources("d"), key_combine.SOURCES)
    assert sum(c["confirmed"] for c in out) == 6
    events, models = key_combine.leave_one_video_out(windows, "picture_only")
    assert sorted(models) == ["a", "b", "c"]
    assert models["a"].names == key_combine.FEATURE_SETS["picture_only"]
    assert sum(c["confirmed"] for c in events["a"]) == 6


def test_feature_sets():
    assert key_combine.sources_for("picture_only") == ("edge",)
    assert key_combine.sources_for("all") == key_combine.SOURCES
    assert not any(f.startswith("edge") for f in key_combine.FEATURE_SETS["no_edge"])
