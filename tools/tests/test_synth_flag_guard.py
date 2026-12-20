import csv

import pytest
import synth_flag_guard as g


def clips(rows):
    return [
        {
            "clip": c,
            "default_score": str(ds),
            "default_rms_db": str(dr),
            "v_score": str(vs),
            "v_rms_db": str(vr),
        }
        for c, ds, dr, vs, vr in rows
    ]


def test_clip_variants_lists_score_columns_without_default():
    assert g.clip_variants(clips([("a", 1, 0, 1, 0)])) == ["v"]
    assert g.clip_variants([]) == []


def test_pass_needs_mean_not_worse_and_no_clip_over_the_bars():
    ok = g.clip_verdict(clips([("a", 1.0, 2.0, 0.9, 1.0), ("b", 2.0, 0, 2.0, 1.0)]), "v")
    assert ok["pass"] and not ok["worse_score"] and not ok["worse_rms"]


def test_one_clip_worse_than_the_score_bar_fails_even_when_the_mean_improves():
    v = g.clip_verdict(clips([("a", 1.0, 0, 1.5, 0), ("b", 4.0, 0, 2.0, 0)]), "v")
    assert v["mean_score"] == (2.5, 1.75)
    assert v["worse_score"] == [("a", 1.0, 1.5)]
    assert not v["pass"]


def test_rms_bar_uses_the_absolute_delta_and_ignores_a_shrinking_error():
    v = g.clip_verdict(clips([("a", 1, 0.9, 1, -4.5), ("b", 1, 6.0, 1, 0.1)]), "v")
    assert [c for c, _, _ in v["worse_rms"]] == ["a"]


def test_a_mean_score_that_gets_worse_fails_without_any_single_clip_over_the_bar():
    v = g.clip_verdict(clips([("a", 1.0, 0, 1.2, 0), ("b", 1.0, 0, 1.2, 0)]), "v")
    assert not v["worse_score"] and not v["pass"]


def test_score_bar_allows_exactly_0_30_and_rejects_0_31():
    ok = g.clip_verdict(clips([("a", 1.0, 0, 1.3, 0), ("b", 2.0, 0, 1.5, 0)]), "v")
    assert not ok["worse_score"] and ok["pass"]
    bad = g.clip_verdict(clips([("a", 1.0, 0, 1.31, 0), ("b", 2.0, 0, 1.0, 0)]), "v")
    assert [c for c, _, _ in bad["worse_score"]] == ["a"] and not bad["pass"]


def test_non_finite_clip_values_are_rejected():
    for bad in ("nan", "inf"):
        with pytest.raises(ValueError, match="not finite"):
            g.clip_verdict(clips([("a", 1.0, 0, 1.0, float(bad))]), "v")


def test_program_moves_counts_centroid_only_programs_like_the_audit(tmp_path):
    p = tmp_path / "p.csv"
    with p.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["entry", "family", "variant", "d_rms_db", "d_centroid_hz", "d_max_band_db"])
        w.writerow(["a", "synth", "x", 0.0, 6, 0])  # moved by centroid only
        w.writerow(["b", "synth", "x", 0.0, -600, 0])  # moved and over by centroid only
        w.writerow(["c", "synth", "x", 0.0, 4, 0])  # not moved
    m = g.program_moves(p, "x")["synth"]
    assert m == {"moved": 2, "lower": 0, "higher": 0, "over": 1, "median": 0.0}


def test_program_moves_counts_sign_over_and_median_per_family(tmp_path):
    p = tmp_path / "p.csv"
    with p.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["entry", "family", "variant", "d_rms_db", "d_centroid_hz", "d_max_band_db"])
        for fam, v, d in [
            ("synth", "x", -4.0),
            ("synth", "x", 1.0),
            ("synth", "x", 0.01),
            ("synth", "y", 9.0),
            ("piano", "x", 3.5),
        ]:
            w.writerow([f"{fam}{d}", fam, v, d, 0, 0])
    m = g.program_moves(p, "x")
    assert m["synth"] == {"moved": 2, "lower": 1, "higher": 1, "over": 1, "median": -1.5}
    assert m["piano"]["higher"] == 1 and "organ" not in m


def test_committed_clips_oracle_and_filter_gain_fail_the_d22_bar():
    rows = g.load_clips()
    assert len(rows) == 16
    oracle = g.clip_verdict(rows, "synth-oracle")
    assert oracle["mean_score"] == (2.708, 2.64)
    assert [c for c, _, _ in oracle["worse_score"]] == ["synth_80s"]
    assert [c for c, _, _ in oracle["worse_rms"]] == ["synth_megaline"]
    assert not oracle["pass"]
    gain = g.clip_verdict(rows, "synth-filter-gain")
    assert [c for c, _, _ in gain["worse_score"]] == ["super_lp24_sidechain", "synth_80s"]
    assert not gain["pass"]
    assert gain["mean_abs_rms_db"] == (3.39, 4.08)


def test_committed_audit_counts_match_the_published_78_and_67_over():
    for label, over in (("synth-filter-gain", 78), ("synth-oracle", 67)):
        moves = g.program_moves(g.PROGRAMS_CSV, g.AUDIT_VARIANT[label])
        assert sum(m["over"] for m in moves.values()) == over


def test_main_prints_a_verdict_and_rejects_unknown_variants(capsys):
    assert g.main(["--variants", "synth-oracle"]) == 0
    out = capsys.readouterr().out
    assert "synth-oracle: FAIL" in out and "synth_80s" in out
    with pytest.raises(SystemExit):
        g.main(["--variants", "nope"])
