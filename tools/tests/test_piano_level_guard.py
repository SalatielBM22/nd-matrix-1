import json
from pathlib import Path

import piano_level_guard as g
import pytest

DATA = Path(__file__).resolve().parents[2] / "docs/research/data/piano-level-clips.json"


def clips(**rows):
    """{clip: {label: (rms, score)}} -> the load_clips shape."""
    return {
        c: {k: {"rms_delta_db": v[0], "score": v[1]} for k, v in vs.items()}
        for c, vs in rows.items()
    }


def test_a_candidate_that_helps_every_clip_passes():
    c = clips(a={"default": (-3, 2.0), "x": (-1, 1.9)}, b={"default": (2, 1.0), "x": (1, 1.0)})
    v = g.guard(c, "x")
    assert v["passes"] and v["mean_abs_rms_cand"] < v["mean_abs_rms_base"]


def test_one_clip_worse_than_point_three_fails():
    c = clips(a={"default": (0, 1.0), "x": (0, 1.4)}, b={"default": (0, 2.0), "x": (0, 0.0)})
    v = g.guard(c, "x")
    assert not v["checks"]["no_clip_worse_than_0.3"]
    assert v["checks"]["mean_score_not_worse"] and not v["passes"]


def test_a_level_error_that_grows_fails_even_with_a_good_score():
    c = clips(a={"default": (-1, 1.0), "x": (-9, 0.5)})
    v = g.guard(c, "x")
    assert v["checks"]["mean_score_not_worse"] and not v["checks"]["mean_abs_rms_not_worse"]


def test_missing_variant_is_an_error():
    with pytest.raises(ValueError):
        g.guard(clips(a={"default": (0, 1.0)}), "x")


def test_load_clips_and_cli_exit_code(tmp_path, capsys):
    res = tmp_path / "r.json"
    res.write_text(
        json.dumps(
            {
                "segments": [
                    {
                        "id": "a",
                        "variants": [
                            {"label": "default", "rms_delta_db": -2.0, "score": 1.0},
                            {"label": "bad", "rms_delta_db": -12.0, "score": 2.0},
                        ],
                    }
                ]
            }
        )
    )
    assert g.main(["check", str(res), "--candidate", "bad"]) == 1
    assert '"passes": false' in capsys.readouterr().out
    out = tmp_path / "t.json"
    assert g.main(["table", str(res), "--out", str(out)]) == 0
    assert json.loads(out.read_text())["a"]["bad"]["score"] == 2.0


def committed():
    return json.loads(DATA.read_text(encoding="utf-8"))


def test_committed_clips_default_level_is_within_four_db_at_transcribed_velocities():
    """VERIFIED (run, D331): the default piano level on six clips at the played velocities."""
    for clip, v in committed().items():
        assert abs(v["default"]["rms_delta_db"]) <= 4.0, clip


def test_committed_clips_uniform_velocity_100_is_the_audit_artefact():
    """The audit's +8.5 dB on Velvet is the replay velocity, not the engine."""
    c = committed()
    for clip, v in c.items():
        if "vel-100" in v:
            assert v["vel-100"]["rms_delta_db"] - v["default"]["rms_delta_db"] > 5.0, clip


def test_committed_clips_keep_slew_and_chain_opt_in():
    """D22: `--piano-slew-fw` is 10 to 16 dB under every clip; the chain fails the guard."""
    c = committed()
    slewed = {clip: v for clip, v in c.items() if "slew" in v}
    assert len(slewed) == 5
    for clip, v in slewed.items():
        assert v["slew"]["rms_delta_db"] <= -10.0, clip
    assert not g.guard(c, "piano-chain")["passes"]
    assert not g.guard(c, "slew")["passes"]


def write(tmp_path, name, segs):
    p = tmp_path / name
    p.write_text(
        json.dumps(
            {
                "segments": [
                    {
                        "id": cid,
                        "variants": [
                            {"label": k, "rms_delta_db": v[0], "score": v[1]} for k, v in vs.items()
                        ],
                    }
                    for cid, vs in segs.items()
                ]
            }
        )
    )
    return str(p)


def test_conflicting_duplicate_measurements_are_rejected(tmp_path):
    a = write(tmp_path, "a.json", {"c": {"default": (0, 1.0)}})
    b = write(tmp_path, "b.json", {"c": {"default": (0, 1.5)}})
    with pytest.raises(ValueError, match="conflicting"):
        g.load_clips([a, b])


def test_identical_duplicate_measurements_are_accepted(tmp_path):
    a = write(tmp_path, "a.json", {"c": {"default": (0, 1.0)}})
    b = write(tmp_path, "b.json", {"c": {"default": (0, 1.0)}})
    assert g.load_clips([a, b])["c"]["default"]["score"] == 1.0


def test_a_clip_without_the_candidate_fails_the_guard():
    c = clips(a={"default": (0, 1.0), "x": (0, 0.5)}, b={"default": (0, 1.0)})
    v = g.guard(c, "x")
    assert v["missing"] == ["b"] and not v["checks"]["complete_coverage"] and not v["passes"]


def test_a_clip_without_the_baseline_fails_the_guard():
    c = clips(a={"default": (0, 1.0), "x": (0, 0.5)}, b={"x": (0, 1.0)})
    assert g.guard(c, "x")["missing"] == ["b"]


def test_mean_score_uses_a_tolerance_not_exact_zero():
    c = clips(a={"default": (0, 1.0), "x": (0, 1.004)})
    assert g.guard(c, "x")["checks"]["mean_score_not_worse"]
    c = clips(a={"default": (0, 1.0), "x": (0, 1.02)})
    assert not g.guard(c, "x")["checks"]["mean_score_not_worse"]


def test_chain_on_the_committed_clips_is_complete_and_still_fails():
    v = g.guard(committed(), "piano-chain")
    assert v["missing"] == [] and v["mean_d_score"] == pytest.approx(0.013, abs=0.001)
    assert not v["passes"]
