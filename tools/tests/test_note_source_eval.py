"""Tests for tools/note_source_eval.py (frozen split and paired bootstrap)."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import note_source_eval as nse  # noqa: E402

KINDS = {
    **{f"p{i}": "piano" for i in range(6)},
    **{f"o{i}": "organ" for i in range(5)},
    "a0": "arp",
    "a1": "arp",
    "m0": "key",
}


def test_split_takes_the_quota_per_kind_and_keeps_the_rest_in_dev():
    sp = nse.split_clips(KINDS)
    kinds = [KINDS[c] for c in sp["test"]]
    assert kinds.count("piano") == 3 and kinds.count("organ") == 2 and kinds.count("arp") == 1
    assert "m0" in sp["dev"] and set(sp["dev"]).isdisjoint(sp["test"])
    assert len(sp["dev"]) + len(sp["test"]) == len(KINDS)


def test_split_is_deterministic_and_ignores_dict_order():
    rev = dict(reversed(list(KINDS.items())))
    assert nse.split_clips(KINDS) == nse.split_clips(rev)
    assert nse.split_clips(KINDS, seed="other") != nse.split_clips(KINDS)


def test_split_never_empties_a_kind_from_dev():
    sp = nse.split_clips({"a": "arp", "b": "piano"}, quota={"arp": 5, "piano": 5})
    assert sp == {"dev": ["a", "b"], "test": []}


def test_bootstrap_detects_a_clear_improvement():
    a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]
    b = [x + 1.0 for x in a]  # B is one point worse on every clip
    r = nse.paired_bootstrap(a, b)
    assert r["mean"] == -1.0 and r["hi"] < 0 and r["n"] == 6
    assert nse.verdict(r, 0.26) == "a_better"
    assert nse.verdict(nse.paired_bootstrap(b, a), 0.26) == "b_better"


def test_bootstrap_interval_contains_zero_for_noise_and_is_deterministic():
    a = [1.0, 2.0, 3.0, 4.0]
    b = [1.3, 1.6, 3.3, 3.6]  # mean difference 0, differences of both signs
    r = nse.paired_bootstrap(a, b)
    assert r["lo"] <= 0 <= r["hi"] and nse.verdict(r, 0.26) == "no_difference"
    assert r == nse.paired_bootstrap(a, b)


def test_verdict_needs_the_mean_to_beat_the_noise_floor():
    r = {"n": 6, "mean": -0.2, "lo": -0.3, "hi": -0.1}  # interval excludes 0, mean below floor
    assert nse.verdict(r, 0.26) == "no_difference"
    assert nse.verdict(r, 0.1) == "a_better"


def test_bootstrap_rejects_mismatched_or_empty_lists():
    with pytest.raises(ValueError):
        nse.paired_bootstrap([1.0], [1.0, 2.0])
    with pytest.raises(ValueError):
        nse.paired_bootstrap([], [])


def test_compare_skips_clips_missing_from_either_side():
    a = {"x": 1.0, "y": 2.0, "z": 3.0}
    b = {"x": 2.0, "y": 3.0}
    r = nse.compare(a, b, ["x", "y", "z", "w"], "piano_uniform")
    assert r["clips"] == ["x", "y"] and r["mean"] == -1.0 and r["floor"] == 0.26
