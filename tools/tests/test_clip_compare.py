"""Tests for tools/clip_compare.py (source agreement and pack-vs-best-source verdict)."""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import clip_compare as cc  # noqa: E402


def ev(midi, on):
    return {"midi": midi, "onset_s": on, "offset_s": on + 0.2, "velocity": 80}


REF = [ev(60, 1.0), ev(62, 2.0), ev(64, 3.0), ev(65, 4.0)]


def test_onset_f1_counts_one_to_one_matches_within_tolerance():
    est = [ev(60, 1.03), ev(62, 2.2), ev(64, 3.0), ev(64, 3.01)]
    r = cc.onset_f1(REF, est, 0.05)
    assert (r["tp"], r["n_ref"], r["n_est"]) == (2, 4, 4)
    assert r["precision"] == 0.5 and r["recall"] == 0.5 and r["f1"] == 0.5


def test_onset_f1_pitchless_ignores_octave():
    est = [ev(72, 1.0)]
    assert cc.onset_f1(REF, est, 0.05)["tp"] == 0
    assert cc.onset_f1(REF, est, 0.05, pitch=False)["tp"] == 1


def test_onset_f1_empty_sides_are_zero():
    assert cc.onset_f1(REF, [], 0.05)["f1"] == 0.0
    assert cc.onset_f1([], REF, 0.05)["f1"] == 0.0


def test_agreement_matrix_is_pairwise_f1():
    m = cc.agreement_matrix({"a": REF, "b": REF[:2], "c": []})
    assert m["a"]["a"] == 1.0
    assert m["a"]["b"] == m["b"]["a"] == round(2 * 1.0 * 0.5 / 1.5, 3)
    assert m["a"]["c"] == 0.0


def test_verdict_pack_beats_best_raw_source():
    v = cc.verdict({"transkun": 5.0, "dettato": 3.0, "muscriptor": 6.0, "consensus": 2.5})
    assert v["best_raw"] == "dettato" and v["best_pack"] == "consensus"
    assert v["pack_beats_best_raw"] and v["delta"] == -0.5


def test_verdict_pack_loses_and_ties_do_not_count_as_wins():
    lose = cc.verdict({"transkun": 1.0, "consensus": 2.0, "held_keys": 3.0})
    assert not lose["pack_beats_best_raw"] and lose["delta"] == 1.0
    assert not cc.verdict({"transkun": 2.0, "consensus": 2.0})["pack_beats_best_raw"]


def test_verdict_without_pack_source_is_none():
    assert cc.verdict({"transkun": 1.0, "dettato": 2.0})["best_pack"] is None


def test_verdict_needs_a_margin_to_count_as_a_win():
    near = cc.verdict({"transkun": 3.0, "consensus": 2.9})
    assert near["delta"] == -0.1 and not near["pack_beats_best_raw"]
    assert cc.verdict({"transkun": 3.0, "consensus": 2.6})["pack_beats_best_raw"]
