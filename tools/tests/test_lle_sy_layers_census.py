import csv
from types import SimpleNamespace

import lle_program_census as census
import lle_sy_layers_census as s
import numpy as np


def test_plain_census_is_unchanged_by_the_opt_in_config():
    """Importing the config must not add jobs, tags or env to the plain census."""
    assert census.plan("sample") == [("pno-key", "plain"), ("sy-key", "sy")]
    assert census.plan("piano+sample") == [("pno-key", "plain"), ("sy-key", "sy")]
    assert census.plan("organ+synth") == [("pno-key", "plain"), ("pno-key", "route")]
    assert census.TICKS["pno-key"] == 12000 and census.TICKS["sy-key"] == 12000
    plain = {("pno-key", "plain"): 0, ("pno-key", "route"): 1, ("sy-key", "sy"): 2}
    assert {k: v for k, v in census.GROUP_ORDER.items() if k in plain} == plain
    assert s.TAG not in {tag for _, tag in census.GROUP_ORDER}
    assert s.CONTROL_TAG not in {tag for _, tag in census.GROUP_ORDER}


def test_config_is_default_off_and_sets_only_the_layer_flag():
    assert s.SY_LAYERS_ENV == {"NS4_LLE_SY_LAYERS": "1"}
    assert dict(s.RUNS) == {"sy0": {}, "syl": {"NS4_LLE_SY_LAYERS": "1"}}
    assert s.SCENARIO == "sy-key"


def test_split_layers_separates_sample_letters_from_other_layers():
    assert s.split_layers("synth_a:Sample;synth_b:Sample;synth_c:Sample") == ("A+B+C", "")
    assert s.split_layers("piano_a:piano;synth_b:Sample") == ("B", "piano_a")
    assert s.split_layers("synth_a:Analog;synth_c:Sample") == ("C", "synth_a")


def causes_csv(tmp_path):
    p = tmp_path / "causes.csv"
    with p.open("w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["entry", "name", "layers", "primary"])
        w.writerow(["Program/Bank A/Choral Pad.ns4p", "Choral Pad", "synth_a:Sample", "sample_bc"])
        w.writerow(["Program/Bank A/12dB Sweep.ns4p", "12dB Sweep", "synth_a:Analog", "synth_tap"])
    return p


def test_cause_programs_selects_only_sample_bc_rows(tmp_path):
    rows = s.cause_programs(causes_csv(tmp_path))
    assert list(rows) == ["Program/Bank A/Choral Pad.ns4p"]


def test_wanted_keeps_ranking_order_and_limit(tmp_path):
    rk = tmp_path / "rank.csv"
    rk.write_text(
        "entry,engines,sample_layers\n"
        "Program/Bank A/12dB Sweep.ns4p,synth,0\n"
        "Program/Bank A/Choral Pad.ns4p,sample,1\n"
    )
    args = SimpleNamespace(causes=causes_csv(tmp_path), ranking=rk, limit=None)
    assert [p["entry"] for p in s.wanted(args)] == ["Program/Bank A/Choral Pad.ns4p"]
    args.limit = 0
    assert s.wanted(args) == []


def test_status_and_cause_report_the_flag_delta():
    on = {
        "lle_host_audible": True,
        "lle_lane_audible": False,
        "worst_band_delta_db": 3.0,
        "lle_host_peak_dbfs": -40.0,
    }
    off = {**on, "lle_host_peak_dbfs": -46.0}
    assert s.status_of(on, off) == "compared"
    assert s.status_of(None, off) == "not_run"
    text = s.cause_of("compared", on, off, "piano_a")
    assert "+6.0 dB re flag off" in text and "piano_a" in text
    silent_off = {**off, "lle_host_peak_dbfs": None}
    assert "silent with the flag off" in s.cause_of("compared", on, silent_off, "")
    assert "host silent" in s.cause_of("lle_silent", on, off, "")
    assert s.cause_of("not_run", None, None, "") == "not run"


def test_collect_skips_programs_that_did_not_run(tmp_path):
    prog = {"entry": "Program/Bank A/Choral Pad.ns4p", "engines": "sample", "sample_layers": "1"}
    assert s.collect_row(tmp_path, prog, {"layers": "synth_a:Sample"}) is None


def test_flag_effect_compares_the_host_digest_of_the_two_runs(tmp_path):
    for tag, h in ((s.TAG, "aa"), (s.CONTROL_TAG, "bb")):
        d = tmp_path / "W" / "Prog"
        d.mkdir(parents=True, exist_ok=True)
        (d / f"log_{tag}.txt").write_text(
            "sy-key@12000 sy    driven hash=11 frames=1 peak=3f000000\n"
            f"sy-key@12000 host  driven hash={h} frames=1 peak=3d000000 first=5\n"
        )
    assert s.flag_effect(tmp_path / "W", "Prog") == "changes_host"
    (tmp_path / "W" / "Prog" / f"log_{s.CONTROL_TAG}.txt").write_text(
        "sy-key@12000 host  driven hash=aa frames=1 peak=3d000000\n"
    )
    assert s.flag_effect(tmp_path / "W", "Prog") == "no_change"
    assert s.flag_effect(tmp_path / "W", "Missing") == "unknown"


def test_a_row_the_flag_does_not_move_says_so():
    on = {"lle_host_peak_dbfs": -20.0}
    assert "bit-identical" in s.cause_of("compared", on, on, "piano_a", "no_change")


def test_gap_is_native_minus_lle_and_none_when_a_side_is_missing():
    assert s.gap(-12.0, -20.0) == 8.0
    assert s.gap(None, -12.0) is None
    assert s.gap(-20.0, None) is None


def test_residual_rms_is_the_rms_of_the_difference_in_dbfs():
    off = np.zeros(1000)
    on = off + 0.1
    assert abs(s.residual_rms_db(on, off) - (-20.0)) < 1e-9
    assert s.residual_rms_db(off, off) is None
    assert s.residual_rms_db(np.zeros(0), off) is None
    assert abs(s.residual_rms_db(on, off[:10]) - (-20.0)) < 1e-9


def test_boot_kind_defaults_to_generic_and_reads_the_marker(tmp_path):
    assert s.boot_kind(tmp_path) == "generic"
    (tmp_path / "boot_kind").write_text("program\n")
    assert s.boot_kind(tmp_path) == "program"


def test_program_boot_log_is_opt_in():
    base = ["run", "--work", "W", "--ranking", "r", "--causes", "c"]
    base += ["--images", "i", "--backup", "b", "--bin", "n"]
    assert s.build_parser().parse_args(base).program_boot_log is False
    assert s.build_parser().parse_args([*base, "--program-boot-log"]).program_boot_log is True
