import csv

import lle_silent_causes as c


def exp(**layers):
    """`program_expect.expect`-shaped dict; each layer is `(gain, level)`."""
    return {
        "layers": {n: {"gain": g, "level": lv} for n, (g, lv) in layers.items()},
        "arp": False,
    }


def prog(**synth_modes):
    d = {"organ": {"model": "B3", "model_b": "Vox"}, "synth": {}}
    for k in "abc":
        d["synth"][f"layer_{k}"] = {"osc_mode": synth_modes.get(k, "Analog")}
    return d


def test_slug_matches_the_census_world_directory():
    assert c.slug("Program/Bank A/12dB Sweep.ns4p") == "Bank_A_12dB_Sweep"
    assert c.name_of("Program/Bank A/12dB Sweep.ns4p") == "12dB Sweep"


def test_layer_kinds_keeps_only_sounding_layers_with_their_kind():
    e = exp(organ_b=(1.0, 1.0), piano_a=(1.0, 0.5), synth_a=(0.0, 1.0), synth_b=(1.0, 0.0),
            synth_c=(1.0, 1.0))  # fmt: skip
    got = c.layer_kinds(prog(c="Sample"), e)
    assert got == [
        {"name": "organ_b", "kind": "Vox"},
        {"name": "piano_a", "kind": "piano"},
        {"name": "synth_c", "kind": "Sample"},
    ]


def test_synth_layer_is_silent_or_served_only_by_the_tap_probe():
    lay = [{"name": "synth_a", "kind": "Analog"}]
    assert c.lanes_missing(lay, {"plain": "lle_silent"}, None) == ["synth"]
    assert c.lanes_missing(lay, {"plain": "lle_silent"}, 0.0) == ["synth"]
    assert c.lanes_missing(lay, {"plain": "lle_silent"}, 0.05) == ["synth_tap"]


def test_sample_layers_follow_the_sy_key_status_and_layer_slots():
    a = [{"name": "synth_a", "kind": "Sample"}]
    ab = a + [{"name": "synth_b", "kind": "Sample"}]
    b_only = [{"name": "synth_b", "kind": "Sample"}]
    assert c.lanes_missing(a, {"sy": "lle_silent"}, None) == ["sample"]
    assert c.lanes_missing(a, {"sy": "compared"}, None) == []
    assert c.lanes_missing(ab, {"sy": "compared"}, None) == ["sample_bc"]
    assert c.lanes_missing(b_only, {"sy": "compared"}, None) == ["sample_bc"]


def test_piano_and_organ_lanes():
    assert c.lanes_missing([{"name": "piano_a", "kind": "piano"}], {}, None) == ["piano"]
    org = [{"name": "organ_a", "kind": "B3"}]
    assert c.lanes_missing(org, {"plain": "compared"}, None) == []
    assert c.lanes_missing(org, {"plain": "lle_silent"}, None) == ["organ"]


def test_primary_follows_the_priority_order():
    assert c.primary_of(["piano", "synth"]) == "synth"
    assert c.primary_of(["piano", "synth_tap"]) == "synth_tap"
    assert c.primary_of(["organ", "sample_bc"]) == "sample_bc"
    assert c.primary_of([]) == "audible"


def test_classify_row_reasons(monkeypatch):
    e = {"entry": "Program/Bank A/X.ns4p"}
    monkeypatch.setattr(c.pe, "expect", lambda d, k: exp(synth_a=(1.0, 1.0)) | {"arp": True})
    r = c.classify_row(e["entry"], prog(), {"plain": "lle_silent"}, None)
    assert (r["primary"], r["missing"], r["arp"], r["layers"]) == (
        "synth",
        "synth",
        1,
        "synth_a:Analog",
    )
    monkeypatch.setattr(c.pe, "expect", lambda d, k: exp(synth_a=(1.0, 1.0)))
    r = c.classify_row(
        e["entry"], prog(a="Sample"), {"plain": "lle_silent", "sy": "compared"}, None
    )
    assert (r["primary"], r["missing"]) == ("scenario", "")
    monkeypatch.setattr(c.pe, "expect", lambda d, k: exp(synth_a=(0.0, 1.0)))
    r = c.classify_row(e["entry"], prog(), {"plain": "lle_silent"}, None)
    assert (r["primary"], r["key_sounding"]) == ("key_silent", 0)


def test_read_status_probe_and_summary_round_trip(tmp_path):
    p = tmp_path / "census.csv"
    p.write_text(
        "entry,config,status\nA,plain,lle_silent\nA,sy,compared\nB,plain,compared\n",
        encoding="utf-8",
    )
    st = c.read_status(p)
    assert st == {"A": {"plain": "lle_silent", "sy": "compared"}, "B": {"plain": "compared"}}
    assert c.silent(st["A"]) and not c.silent(st["B"])
    q = tmp_path / "probe.csv"
    q.write_text("entry,peak\nA,0.25\n", encoding="utf-8")
    assert c.read_probe(q) == {"A": 0.25}
    assert c.read_probe(None) == {} and c.read_probe(tmp_path / "none.csv") == {}
    rows = [
        {"plain": "lle_silent", "primary": "synth", "missing": "synth+piano"},
        {"plain": "lle_silent", "primary": "piano", "missing": "piano"},
        {"plain": "compared", "primary": "audible", "missing": ""},
    ]
    assert c.summarize(rows) == {
        "silent": 2, "primary": {"synth": 1, "piano": 1}, "lane": {"synth": 1, "piano": 2},
    }  # fmt: skip
    out = tmp_path / "o" / "causes.csv"
    c.write_csv([dict.fromkeys(c.FIELDS, "x")], out)
    assert next(csv.DictReader(out.open()))["primary"] == "x"


def test_needs_probe_only_for_non_sample_synth_layers():
    assert c.needs_probe([{"name": "synth_a", "kind": "FM"}])
    assert not c.needs_probe([{"name": "synth_a", "kind": "Sample"}])
    assert not c.needs_probe(
        [{"name": "organ_a", "kind": "B3"}, {"name": "piano_a", "kind": "piano"}]
    )


def test_master_clock_probe_serves_an_arp_synth_layer(monkeypatch):
    monkeypatch.setattr(c.pe, "expect", lambda d, k: exp(synth_a=(1.0, 1.0)) | {"arp": True})
    st = {"plain": "lle_silent"}
    silent_tap = c.classify_row("Program/Bank A/X.ns4p", prog(), st, 0.0)
    assert silent_tap["primary"] == "synth"
    served = c.classify_row("Program/Bank A/X.ns4p", prog(), st, 0.0, 0.01)
    assert (served["primary"], served["probe_mc_peak"]) == ("synth_tap", "0.01")


def test_apply_smp_clears_only_the_piano_and_scenario_primaries_it_compares():
    base = {"entry": "A.ns4p", "plain": "lle_silent"}
    smp = {"A.ns4p": "compared", "B.ns4p": "lle_silent"}
    assert c.apply_smp({**base, "primary": "piano"}, smp)["after"] == c.SMP_COMPARED
    assert c.apply_smp({**base, "primary": "scenario"}, smp)["after"] == c.SMP_COMPARED
    keep = c.apply_smp({**base, "primary": "synth_tap"}, smp)
    assert (keep["after"], keep["smp"]) == ("synth_tap", "compared")
    still = c.apply_smp({**base, "entry": "B.ns4p", "primary": "piano"}, smp)
    assert still["after"] == "piano"
    assert c.apply_smp({**base, "primary": "piano"}, {})["smp"] == ""


def test_read_smp_and_summarize_after(tmp_path):
    p = tmp_path / "s.csv"
    p.write_text("entry,status\nA.ns4p,compared\n")
    assert c.read_smp(p) == {"A.ns4p": "compared"}
    assert c.read_smp(None) == {} and c.read_smp(tmp_path / "none.csv") == {}
    rows = [
        {"plain": "lle_silent", "after": "piano"},
        {"plain": "lle_silent", "after": c.SMP_COMPARED},
        {"plain": "compared", "after": "organ"},
    ]
    assert c.summarize_after(rows) == {"silent": 2, "after": {"piano": 1, c.SMP_COMPARED: 1}}


def test_apply_smp_refreshes_the_gate_text_of_a_lane_primary_only():
    base = {"entry": "A.ns4p", "plain": "lle_silent", "gate": "old"}
    assert c.apply_smp({**base, "primary": "synth"}, {})["gate"] == c.LANES["synth"]
    assert "key word" in c.LANES["synth"]
    assert c.apply_smp({**base, "primary": "scenario"}, {})["gate"] == "old"


def test_update_rejects_a_missing_smp_csv_and_leaves_the_table(tmp_path):
    import argparse

    import pytest

    causes = tmp_path / "causes.csv"
    causes.write_text("entry,primary\nA,piano\n")
    ns = argparse.Namespace(smp=tmp_path / "nope.csv", causes=causes, out=causes)
    with pytest.raises(SystemExit):
        c.cmd_update(ns)
    assert causes.read_text() == "entry,primary\nA,piano\n"
