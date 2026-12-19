"""Tests for tools/organ_level_guard.py (synthetic result files, no audio)."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import organ_level_guard as g  # noqa: E402


def write(tmp: Path, name: str, segs: dict[str, dict[str, tuple[float, float]]]) -> str:
    doc = {
        "segments": [
            {
                "id": sid,
                "variants": [
                    {"label": lab, "score": sc, "rms_delta_db": rms} for lab, (sc, rms) in v.items()
                ],
            }
            for sid, v in segs.items()
        ]
    }
    path = tmp / name
    path.write_text(json.dumps(doc), encoding="utf-8")
    return str(path)


def test_load_clips_reads_score_and_rms_and_filters_by_prefix(tmp_path):
    f = write(tmp_path, "a.json", {"organ_b3": {"default": (7.4, -2.8)}, "x": {"default": (1, 1)}})
    assert g.load_clips(f) == {
        "organ_b3": {"default": {"score": 7.4, "rms": -2.8}},
        "x": {"default": {"score": 1.0, "rms": 1.0}},
    }
    assert list(g.load_clips(f, prefix="organ")) == ["organ_b3"]


def test_a_level_drop_passes_the_score_rule_and_fails_the_level_rule(tmp_path):
    # the score is relative to each signal's total: `chain` can improve it while losing 10 dB
    f = write(tmp_path, "a.json", {"b3": {"default": (7.4, -2.8), "chain": (3.3, -13.4)}})
    r = g.judge_clips(g.load_clips(f), "chain")
    assert r["score_ok"] and not r["level_ok"]
    assert r["mean_abs_rms_cand"] > r["mean_abs_rms_base"]


def test_one_clip_worse_by_more_than_the_limit_fails_the_score_rule(tmp_path):
    f = write(
        tmp_path,
        "a.json",
        {
            "a": {"default": (5.0, 0.0), "c": (2.0, 0.0)},
            "b": {"default": (3.0, 0.0), "c": (3.4, 0.0)},
        },
    )
    r = g.judge_clips(g.load_clips(f), "c")
    assert r["mean_score_cand"] < r["mean_score_base"]
    assert r["worst_clip_worsening"] == pytest.approx(0.4)
    assert not r["score_ok"]
    assert g.judge_clips(g.load_clips(f), "c", max_worse=0.5)["score_ok"]


def test_missing_candidate_raises(tmp_path):
    f = write(tmp_path, "a.json", {"a": {"default": (1.0, 0.0)}})
    with pytest.raises(ValueError):
        g.judge_clips(g.load_clips(f), "chain")


def test_balance_cancels_the_video_gain(tmp_path):
    # the same clips with a +10 dB video gain on both sides give the same balance
    def pair(gain: float):
        o = write(
            tmp_path,
            f"o{gain}.json",
            {"b3": {"default": (1, -2.0 + gain), "chain": (1, -12.0 + gain)}},
        )
        p = write(tmp_path, f"p{gain}.json", {"pn": {"default": (1, 8.0 + gain)}})
        return g.balance(g.load_clips(o), g.load_clips(p), "chain")

    a, b = pair(0.0), pair(10.0)
    assert a["balance_base"] == pytest.approx(b["balance_base"]) == pytest.approx(-10.0)
    assert a["balance_cand"] == pytest.approx(-20.0)
    assert not a["balance_ok"]


def test_verdict_flips_only_when_every_rule_holds(tmp_path):
    o = write(tmp_path, "o.json", {"b3": {"default": (4.0, -3.0), "up": (3.0, 0.0)}})
    p = write(tmp_path, "p.json", {"pn": {"default": (1, 0.0)}})
    assert g.verdict([o], [p], "up")["flip"]
    o2 = write(tmp_path, "o2.json", {"b3": {"default": (4.0, -3.0), "chain": (3.0, -13.0)}})
    v = g.verdict([o2], [p], "chain")
    assert not v["flip"] and v["score_ok"] and not v["level_ok"]


def test_main_prints_a_verdict_and_writes_json(tmp_path, capsys):
    o = write(tmp_path, "o.json", {"b3": {"default": (4.0, -3.0), "chain": (3.0, -13.0)}})
    out = tmp_path / "v.json"
    assert g.main(["--organ", o, "--candidate", "chain", "--json", str(out)]) == 0
    assert "KEEP DEFAULT" in capsys.readouterr().out
    assert json.loads(out.read_text(encoding="utf-8"))["flip"] is False
