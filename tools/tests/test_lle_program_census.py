import csv

import lle_program_census as p


def test_slug_is_directory_safe_and_unique_per_bank():
    assert p.slug("Program/Bank A/12dB Sweep.ns4p") == "Bank_A_12dB_Sweep"
    assert p.slug("Program/Bank B/12dB Sweep.ns4p") != p.slug("Program/Bank A/12dB Sweep.ns4p")


def test_plan_adds_route_for_organ_and_sy_key_for_sample_only():
    assert p.plan("synth") == [("pno-key", "plain")]
    assert p.plan("organ+synth") == [("pno-key", "plain"), ("pno-key", "route")]
    assert p.plan("piano+sample") == [("pno-key", "plain"), ("sy-key", "sy")]


def test_fx_enabled_reads_only_the_sections_the_program_uses():
    decoded = {
        "organ": {"fx": {"reverb": {"enabled": True}, "delay": {"enabled": False}}},
        "synth": {"fx_a": {"mod1": {"enabled": True}, "reverb": {"enabled": False}}},
    }
    assert p.fx_enabled(decoded, "organ") == ["reverb"]
    assert p.fx_enabled(decoded, "synth") == ["mod1"]
    assert p.fx_enabled(decoded, "piano") == []
    assert p.fx_enabled(decoded, "organ+synth") == ["mod1", "reverb"]


def test_decay_delta_is_the_difference_of_the_release_slopes():
    rep = {"release": {"core": {"blocks_db": [-10.0, -30.0]}, "lle": {"blocks_db": [-10.0, -20.0]}}}
    assert p.decay_delta_db(rep) == -10.0
    assert p.decay_delta_db({}) is None


def row(**kw):
    base = {
        "engine": "synth",
        "scenario": "pno-key",
        "config": "plain",
        "lle_host_audible": False,
        "lle_lane_audible": False,
        "worst_band_delta_db": None,
        "native_peak_dbfs": -20.0,
    }
    return {**base, **kw}


def test_cause_names_the_first_missing_step_per_engine():
    assert "ns4-y6wg" in p.cause_of(row())
    assert "ns4-d83b" in p.cause_of(row(engine="piano"))
    assert "ns4-jejc" in p.cause_of(row(scenario="sy-key", engine="sample"))
    assert "ns4-xic0" in p.cause_of(row(engine="organ", lle_lane_audible=True))
    assert "ns4-7hud" in p.cause_of(
        row(engine="organ", lle_lane_audible=True, lle_host_audible=True)
    )


def test_status_and_rank_put_compared_rows_first_by_worst_band():
    a = row(lle_host_audible=True, worst_band_delta_db=-5.0)
    b = row(lle_host_audible=True, worst_band_delta_db=30.0)
    c = row(native_peak_dbfs=-10.0)
    d = row(native_peak_dbfs=-30.0)
    for r in (a, b, c, d):
        r["status"] = p.status_of(r)
    ranked = p.rank_rows([c, a, d, b])
    assert [r["rank"] for r in ranked] == [1, 2, 3, 4]
    other = row(config="sy", scenario="sy-key", lle_host_audible=True, worst_band_delta_db=1.0)
    other["status"] = p.status_of(other)
    assert [r["rank"] for r in p.rank_rows([other, *ranked])] == [1, 2, 3, 4, 1]
    assert ranked[0] is b and ranked[1] is a
    assert ranked[2] is c and ranked[3] is d


def test_read_programs_keeps_entry_and_engines(tmp_path):
    f = tmp_path / "r.csv"
    with f.open("w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["entry", "engines", "sample_layers"])
        w.writerow(["Program/Bank A/X.ns4p", "organ+sample", "1"])
    assert p.read_programs(f) == [
        {"entry": "Program/Bank A/X.ns4p", "engines": "organ+sample", "sample_layers": "1"}
    ]


def test_round_row_rounds_floats_only():
    assert p.round_row({"a": 1.2345, "b": "x", "c": None}) == {"a": 1.2, "b": "x", "c": None}


def test_worst_band_skips_bands_below_the_floor():
    rep = {
        "bands_db": {
            "low": {"core": -20.0, "lle": -26.0},
            "high": {"core": -39.0, "lle": -79.0},
            "air": {"core": -95.0, "lle": -120.0},
        }
    }
    assert p.worst_band(rep) == ("high", -40.0)
    assert p.worst_band({"bands_db": {"air": {"core": -95.0, "lle": -99.0}}}) == (None, None)
