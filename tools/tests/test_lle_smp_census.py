import argparse
import json

import lle_smp_census as s


def route(scenario="smp-key", member="Piano/Grand/X.npno"):
    return {"scenario": scenario, "reason": "r", "piano_member": member, "layers": []}


def test_a_piano_without_a_resolved_npno_is_not_run():
    assert s.status_of_row(route(member=None), None) == "no_npno"


def test_status_follows_the_census_status_of_the_row():
    row = {"lle_lane_audible": True, "lle_host_audible": False, "worst_band_delta_db": 3.0}
    assert s.status_of_row(route(), row) == "compared"
    row["worst_band_delta_db"] = None
    assert s.status_of_row(route(), row) == "audible_no_compare"
    silent = {"lle_lane_audible": False, "lle_host_audible": False, "worst_band_delta_db": None}
    assert s.status_of_row(route(), silent) == "lle_silent"
    assert s.status_of_row(route(), None) == "not_run"


def test_a_sy_key_program_never_needs_an_npno():
    row = {"lle_lane_audible": True, "lle_host_audible": True, "worst_band_delta_db": 1.0}
    assert s.status_of_row(route("sy-key", None), row) == "compared"


def test_cause_text_names_the_stand_in_of_each_scenario():
    assert "SMP bus tap stand-in" in s.cause_of(route(), "compared")
    assert "stand-in sample" in s.cause_of(route("sy-key", None), "compared")
    assert "does not resolve" in s.cause_of(route(member=None), "no_npno")
    assert "silent" in s.cause_of(route(), "lle_silent")


def test_wanted_keeps_ranking_programs_whose_cause_primary_is_selected(tmp_path):
    (tmp_path / "r.csv").write_text(
        "entry,engines,sample_layers\nA.ns4p,piano,0\nB.ns4p,synth,0\nC.ns4p,sample,1\n"
    )
    (tmp_path / "c.csv").write_text(
        "entry,primary\nA.ns4p,piano\nB.ns4p,synth_tap\nC.ns4p,scenario\n"
    )
    a = argparse.Namespace(
        ranking=tmp_path / "r.csv", causes=tmp_path / "c.csv", only="piano,scenario", limit=None
    )
    assert [p["entry"] for p in s.wanted(a)] == ["A.ns4p", "C.ns4p"]
    a.limit = 1
    assert [p["entry"] for p in s.wanted(a)] == ["A.ns4p"]


def test_collect_skips_a_program_that_was_not_run(tmp_path):
    assert (
        s.collect_row(
            tmp_path, {"entry": "Program/Bank A/X.ns4p", "engines": "piano", "sample_layers": "0"}
        )
        is None
    )


def test_route_json_round_trip(tmp_path):
    (tmp_path / "route.json").write_text(json.dumps(route()))
    assert s.route_of(tmp_path)["scenario"] == "smp-key"


def test_the_plain_census_is_unchanged_when_no_smp_config_is_selected():
    import lle_program_census as census

    # plain, route and sy jobs and their run lengths and group order are untouched
    assert census.plan("organ") == [("pno-key", "plain"), ("pno-key", "route")]
    assert census.plan("synth") == [("pno-key", "plain")]
    assert census.plan("piano") == [("pno-key", "plain")]
    assert census.plan("organ+sample") == [
        ("pno-key", "plain"),
        ("pno-key", "route"),
        ("sy-key", "sy"),
    ]
    assert all(
        tag != "smp" for e in ("organ", "piano", "synth", "sample") for _, tag in census.plan(e)
    )
    assert census.TICKS["pno-key"] == census.TICKS["sy-key"] == 12000
    order = census.GROUP_ORDER
    assert [order[k] for k in (("pno-key", "plain"), ("pno-key", "route"), ("sy-key", "sy"))] == [
        0,
        1,
        2,
    ]
    # the opt-in config sorts after them and has its own value
    assert order[("smp-key", "smp")] == 4
    assert len(set(order.values())) == len(order)


def test_a_pno_key_row_names_no_stand_in():
    text = s.cause_of(route("pno-key", None), "compared")
    assert "no stand-in" in text and "sample" not in text


def test_smp_worlds_live_apart_from_the_plain_census(tmp_path):
    assert s.smp_work(tmp_path) == tmp_path / "smp"


def test_a_sy_key_run_without_a_sample_is_rejected(tmp_path, monkeypatch):
    import argparse

    import pytest

    monkeypatch.setattr(s.subprocess, "run", lambda *a, **k: None)
    monkeypatch.setattr(s.pe, "decode", lambda *a: {})
    monkeypatch.setattr(s.pe, "expect", lambda *a: {})
    monkeypatch.setattr(s.lsc, "layer_kinds", lambda *a: {})
    monkeypatch.setattr(s.routing, "scenario_for", lambda layers: ("sy-key", "test"))
    args = argparse.Namespace(work=tmp_path, sample=None, bin=tmp_path, backup="b")
    with pytest.raises(SystemExit, match="needs --sample"):
        s.run_program(args, {"entry": "Some/Prog.ns4p"})
