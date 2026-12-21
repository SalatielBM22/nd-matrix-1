"""Tests for tools/note_onset_eval.py (onset F1, union, intersection, paired recall bootstrap)."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import note_onset_eval as ne  # noqa: E402


def n(midi: int, on: float, off: float | None = None) -> dict:
    return {"midi": midi, "onset_s": on, "offset_s": on + 1.0 if off is None else off}


def test_match_is_one_to_one_closest_first():
    truth = [n(60, 1.00)]
    est = [n(60, 1.04), n(60, 1.01)]
    assert ne.match_count(truth, est, 0.05) == 1
    assert ne.matched_flags(truth, est, 0.05) == [True]
    assert ne.match_count(truth, [n(60, 1.20)], 0.10) == 0


def test_pitch_flag_separates_a_wrong_key_from_a_wrong_time():
    truth, est = [n(60, 1.0)], [n(61, 1.0)]
    assert ne.match_count(truth, est, 0.05, pitch=True) == 0
    assert ne.match_count(truth, est, 0.05, pitch=False) == 1


def test_prf_values():
    truth = [n(60, 1.0), n(62, 2.0)]
    est = [n(60, 1.0), n(64, 2.0), n(65, 3.0)]
    p = ne.prf(truth, est, 0.05)
    assert p == {"tp": 1, "recall": 0.5, "precision": 0.333, "f1": 0.4}
    assert ne.prf(truth, [], 0.05)["f1"] == 0.0 and ne.prf([], est, 0.05)["recall"] == 0.0


def test_score_has_every_metric():
    s = ne.score([n(60, 1.0)], [n(60, 1.02)])
    assert s["n_truth"] == 1 and s["n_est"] == 1
    assert s["pitch_50ms"]["f1"] == 1.0 and s["nopitch_100ms"]["f1"] == 1.0
    assert s["cover_exact"] == 1.0 and s["cover_pitch_class"] == 1.0 and s["cover_any"] == 1.0


def test_intersection_and_union_do_not_double_count():
    a = [n(60, 1.0), n(62, 2.0)]
    b = [n(60, 1.05), n(64, 3.0)]
    assert ne.intersection(a, b, 0.1) == [a[0]]
    u = ne.union(a, b, 0.1)
    assert [e["midi"] for e in u] == [60, 62, 64] and len(u) == 3
    assert ne.intersection(a, [], 0.1) == [] and ne.union(a, [], 0.1) == a


def test_window_rebases_to_clip_time():
    ev = [n(60, 99.0), n(62, 101.0), n(64, 130.5)]
    out = ne.window(ev, 100.0, 30.0)
    assert [e["midi"] for e in out] == [62] and out[0]["onset_s"] == pytest.approx(1.0)
    assert out[0]["offset_s"] == pytest.approx(2.0)


def test_paired_recall_bootstrap_is_deterministic_and_signed():
    a = [True] * 30 + [False] * 10
    b = [True] * 10 + [False] * 30
    r = ne.paired_recall_bootstrap(a, b, n_boot=500)
    assert r["mean"] == 0.5 and r["lo"] > 0.0 and r == ne.paired_recall_bootstrap(a, b, n_boot=500)
    same = ne.paired_recall_bootstrap(a, a, n_boot=200)
    assert same == {"mean": 0.0, "lo": 0.0, "hi": 0.0}
    with pytest.raises(ValueError):
        ne.paired_recall_bootstrap([True], [True, False])
