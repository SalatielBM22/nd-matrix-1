"""Tests of tools/organ_farfisa_poke.py."""

import json

import organ_farfisa_poke as p
from organ_level_census import SWELL_BOOT_DB


def test_word_sets_partition_the_reference_words():
    assert [len(p.SETS[s]) for s in ("BLK", "TAB", "C5A", "D76")] == [4, 8, 5, 4]
    assert sorted(p.SETS["ALL"]) == sorted(p.REF)
    assert sorted(p.SETS["REST"] + p.SETS["BLK"]) == sorted(p.REF)
    assert p.SETS["E0"] == []
    assert all(len(v) == 8 for v in p.REF.values())


def test_pokes_text_is_the_dm_poke_format_repeated_per_tick():
    text = p.pokes([0xC2C3C], ticks=(400, 800))
    assert text == "pno1:C2C3C:3EC6F978:400,pno1:C2C3C:3EC6F978:800"
    assert p.pokes([]) == ""
    assert len(p.pokes(p.SETS["ALL"]).split(",")) == 21 * len(p.POKE_TICKS)


def test_pokes_land_after_the_arm_post_and_before_the_key():
    # ARM posts at tick 322 and the key is down at 12000 / 8 = 1500 (D395 note, trace)
    assert all(322 < t < 1500 for t in p.POKE_TICKS)


def test_entry_key_drops_folder_extension_and_spaces():
    assert p.entry_key("Program/Bank C/Farfisa II.ns4p") == "FarfisaII"
    assert p.entry_key("Variants/TinyTransistor_db800000000.ns4p") == "TinyTransistor_db800000000"


def test_programs_names_ten_sounding_files(tmp_path):
    progs = p.programs(tmp_path)
    assert len(progs) == 10
    assert (
        progs["FarfisaII_db000800000"]
        == tmp_path / "programs_var/Variants/FarfisaII_db000800000.ns4p"
    )


def test_native_by_cell_keeps_velocity_100_rows_with_a_native_level():
    rows = [
        {
            "entry": "Program/Bank C/Farfisa II.ns4p",
            "note": 60,
            "velocity": 100,
            "chain_nofx": -13.0,
        },
        {
            "entry": "Program/Bank C/Farfisa II.ns4p",
            "note": 60,
            "velocity": 64,
            "chain_nofx": -99.0,
        },
        {
            "entry": "Program/Bank C/Fan Club Piano.ns4p",
            "note": 60,
            "velocity": 100,
            "chain_nofx": None,
        },
    ]
    assert p.native_by_cell(rows) == {("FarfisaII", 60): -13.0}


def _row(s, prog, host):
    return {"set": s, "prog": prog, "note": 60, "lane": host, "host_dac": host}


def test_report_scores_delta_lane_move_and_share_of_all():
    native = {("a", 60): -10.0, ("b", 60): -10.0}
    rows = [
        _row("E0", "a", -30.0), _row("E0", "b", -20.0),
        _row("ALL", "a", -20.0), _row("ALL", "b", -20.0),
        _row("BLK", "a", -25.0), _row("BLK", "b", -20.0),
    ]  # fmt: skip
    out = p.report(rows, native)
    assert out["E0"]["delta_min"] == -10.0 + 20.0 - SWELL_BOOT_DB
    assert out["E0"]["delta_max"] == -10.0 + 30.0 - SWELL_BOOT_DB
    assert out["ALL"]["delta_sd"] == 0.0
    assert out["ALL"]["lane_move_mean"] == 5.0
    assert out["BLK"]["share_of_all_mean"] == 0.5
    assert out["BLK"]["share_cells"] == 1  # b moved 0 dB under ALL: not a share cell


def test_report_measures_how_far_variants_sit_from_the_all_stops_lane():
    rows = [
        _row("E0", "FarfisaII_db888888888", -26.0),
        _row("E0", "FarfisaII_db000800000", -46.0),
        _row("E0", "FarfisaII_db800000000", -30.0),
        _row("ALL", "FarfisaII_db888888888", -26.0),
        _row("ALL", "FarfisaII_db000800000", -26.0),
        _row("ALL", "FarfisaII_db800000000", -26.0),
    ]
    out = p.report(rows, {})
    assert out["E0"]["family_dev_max"] == 20.0
    assert out["E0"]["family_dev_mean"] == 8.0
    assert out["ALL"]["family_dev_max"] == 0.0
    assert p.reference_cell("TinyTransistor_db800000000", 48) == ("TinyTransistor_db888888888", 48)


def test_report_skips_cells_without_a_host_level():
    rows = [_row("E0", "a", None), _row("E0", "b", -20.0)]
    assert p.report(rows, {("b", 60): -10.0})["E0"]["n"] == 1


def test_main_pokes_and_report_print(tmp_path, capsys):
    p.main(["pokes", "BLK"])
    assert capsys.readouterr().out.strip().startswith("pno1:C2C2C:3F800000:400")
    rows = tmp_path / "rows.jsonl"
    rows.write_text(json.dumps(_row("E0", "FarfisaII", -26.0)) + "\n")
    grid = tmp_path / "grid.json"
    grid.write_text(
        json.dumps(
            {
                "rows": [
                    {"entry": "Farfisa II.ns4p", "note": 60, "velocity": 100, "chain_nofx": -13.0}
                ]
            }
        )
    )
    p.main(["report", str(rows), "--grid", str(grid)])
    assert json.loads(capsys.readouterr().out)["E0"]["n"] == 1
