import json
import math

import lle_layer_slopes_report as r


def record(level_a=127, level_b=0, layer="piano_a", scenario="smp-key") -> dict:
    variants = {"stored": {"lane": -20.0, "host": -30.0, "native": -15.0}}
    for v in r.LEVELS:
        variants[f"L{v}"] = {"lane": -20.0, "host": -30.0 + r.law_db(v), "native": r.law_db(v)}
    for vel, name in r.VELOCITY_VARIANTS:
        variants.setdefault(name, {})["lane"] = -40.0 + 0.2 * vel
    variants["fxoff"] = {"host": -30.0, "native": -18.0}
    return {
        "entry": "Program/Bank A/X.ns4p",
        "scenario": scenario,
        "layer": layer,
        "level_a": level_a,
        "level_b": level_b,
        "enabled_b": False,
        "fx": {"reverb": True, "comp": False},
        "variants": variants,
    }


def test_the_law_is_the_squared_fader():
    assert r.law_db(127) == 0
    assert math.isclose(r.law_db(64), 20 * math.log10((64 / 127) ** 2))


def test_level_slopes_are_one_for_the_law_and_zero_for_a_flat_tap():
    row = r.row_of(record())
    assert math.isclose(row["host_level_slope"], 1.0)
    assert math.isclose(row["native_level_slope"], 1.0)
    assert math.isclose(row["lane_level_slope"], 0.0, abs_tol=1e-9)
    assert math.isclose(row["lane_vel_slope"], 0.2)


def test_the_census_gap_splits_into_tap_part_and_rest():
    row = r.row_of(record())
    assert math.isclose(row["gap_census"], row["tap_part"] + row["rest_stored"])
    assert math.isclose(row["tap_part"], -30.0 + r.DAC_DB + 20.0)
    assert math.isclose(row["resid_fxoff"], -18.0 - (-30.0 + r.DAC_DB))


def test_the_other_piano_layer_adds_its_fader_as_a_copy():
    row = r.row_of(record(level_a=127, level_b=78))
    assert math.isclose(row["copy_db"], 20 * math.log10(1 + (78 / 127) ** 2))
    assert math.isclose(row["chain_db"], row["tap_part"] - row["copy_db"])


def test_layer_b_and_sample_rows_use_their_own_fader():
    b = r.row_of(record(level_a=64, level_b=127, layer="piano_b"))
    assert b["fader_db"] == 0
    s = r.row_of(record(level_a=64, level_b=127, layer="synth_a", scenario="sy-key"))
    assert s["copy_db"] == 0 and math.isclose(s["fader_db"], r.law_db(64))


def test_a_slope_needs_two_values():
    assert r.slope([(0, 1.0), (1, None)]) is None


def test_main_writes_a_row_per_record(tmp_path, capsys):
    (tmp_path / "a.json").write_text(json.dumps(record()))
    out = tmp_path / "o.csv"
    assert r.main(["--work", str(tmp_path), "--out", str(out)]) == 0
    head, first = out.read_text().splitlines()[:2]
    assert head.startswith("entry,scenario,layer") and first.startswith("Program/Bank A/X.ns4p")
    assert "smp-key, reverb_global=0 (1 programs)" in capsys.readouterr().out


def test_main_fails_on_an_empty_work_dir(tmp_path):
    assert r.main(["--work", str(tmp_path), "--out", str(tmp_path / "o.csv")]) == 1


def test_reverb_global_rows_carry_no_fader_parts():
    row = r.row_of(record() | {"reverb_global": 1})
    assert row["reverb_global"] == 1 and row["gap_census"] is not None
    assert row["chain_db"] is None and row["resid_iso"] is None


def test_a_saved_piano_b_record_stays_out_of_the_report(tmp_path, capsys):
    (tmp_path / "b.json").write_text('{"entry": "b", "layer": "piano_b"}')
    assert r.main(["--work", str(tmp_path), "--out", str(tmp_path / "o.csv")]) == 1
    assert "piano B" in capsys.readouterr().err
