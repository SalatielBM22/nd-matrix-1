from pathlib import Path

import organ_piano_balance as b
import pytest


def prog(sei_bits: int, other: int = 0b1110001) -> bytes:
    data = bytearray(868)
    data[b.SECTION_BYTE] = other | (sei_bits << 1)
    return bytes(data)


def test_section_bits_round_trip_and_keep_the_other_bits():
    data = prog(0b101, other=0b0110001)  # bits 4 and 5 set, as in B3 Old Forest (0b111010)
    assert b.section_bits(data) == 0b101
    for want in range(8):
        out = b.with_sections(data, want)
        assert b.section_bits(out) == want
        assert out[b.SECTION_BYTE] & ~0b1110 == data[b.SECTION_BYTE] & ~0b1110
        assert out[:83] == data[:83] and out[84:] == data[84:]


def test_with_sections_rejects_out_of_range():
    with pytest.raises(ValueError):
        b.with_sections(prog(0), 8)


def test_check_sections_flags_a_layout_mismatch():
    data = prog(0b101)
    b.check_sections(data, {"global": {"section_enable_i": 5}})
    with pytest.raises(ValueError):
        b.check_sections(data, {"global": {"section_enable_i": 4}})


def test_organ_programs_need_the_organ_bit_and_an_enabled_layer():
    rows = [
        {"entry": "a", "sei": 4, "organ_a": True, "organ_b": False},
        {"entry": "b", "sei": 2, "organ_a": True, "organ_b": True},
        {"entry": "c", "sei": 7, "organ_a": False, "organ_b": False},
        {"entry": "d", "sei": 5, "organ_a": False, "organ_b": True},
    ]
    assert b.organ_programs(rows) == ["a", "d"]


def test_deltas_use_the_swell_corrected_lle_lane():
    row = b.add_deltas(
        {
            "organ_def": -10.0,
            "organ_legacy": -10.0,
            "organ_chain": -20.0,
            "organ_def_nofx": -13.0,
            "organ_chain_nofx": -22.0,
            "piano_def": -14.0,
            "piano_chain": -16.0,
            "host_dac": -30.0 - b.SWELL_BOOT_DB,
        }
    )
    assert row["def"] == pytest.approx(4.0)
    assert row["chain"] == pytest.approx(-6.0)
    assert row["chain_pchain"] == pytest.approx(-4.0)
    assert row["lle_organ"] == pytest.approx(-30.0)
    assert row["lle_pchain"] == pytest.approx(row["lle_organ"] + 16.0)
    assert row["def_minus_lle"] == pytest.approx(-13.0 - row["lle_organ"])


def test_deltas_are_none_without_an_operand():
    row = b.add_deltas({"organ_def": -10.0})
    assert row["def"] is None and row["lle_pchain"] is None and row["chain_minus_lle"] is None


def test_summarize_counts_only_present_values():
    got = b.summarize([{"def": 2.0}, {"def": 4.0}, {"def": None}])
    assert got["def"] == {"n": 2, "mean": 3.0, "median": 3.0, "sd": 1.0}
    assert got["chain"]["n"] == 0 and got["chain"]["mean"] is None


def test_sweep_row_balance_is_organ_minus_piano():
    row = b.sweep_row("60", 40, -17.0, -29.0, -26.0)
    assert row["def_balance"] == pytest.approx(12.0) and row["velocity"] == 40
    assert b.sweep_row("60", 40, None, -29.0, None)["def_balance"] is None


def test_listing_cache_is_rebuilt_when_the_key_changes(tmp_path, monkeypatch):
    import argparse

    ns4 = tmp_path / "ns4.exe"
    ns4.write_bytes(b"x")
    args = argparse.Namespace(ns4=ns4, programs_root=tmp_path)
    calls = []
    monkeypatch.setattr(b, "list_programs", lambda *a: calls.append(1) or [{"entry": "e"}])
    cache = tmp_path / "programs.json"
    assert b.load_listing(cache, args) == [{"entry": "e"}] and len(calls) == 1
    assert b.load_listing(cache, args) == [{"entry": "e"}] and len(calls) == 1  # cache hit
    args.programs_root = tmp_path / "other"
    b.load_listing(cache, args)
    assert len(calls) == 2  # another bank root rebuilds


def test_measure_writes_section_variants_and_renders_them(tmp_path, monkeypatch):
    import argparse
    import json

    src = tmp_path / "Program" / "Bank A" / "P.ns4p"
    src.parent.mkdir(parents=True)
    src.write_bytes(prog(0b111))
    info = {"global": {"section_enable_i": 7}, "organ": {"model": "B3", "model_b": "B3"}}
    seen = []

    class Done:
        stdout = json.dumps(info).encode()

    monkeypatch.setattr(b.subprocess, "run", lambda *a, **k: Done())

    def fake_run(cmd, env=None, check=True):
        if "store-program" in cmd:
            Path(cmd[3]).write_bytes(Path(cmd[2]).read_bytes())
        elif "render-patch" in cmd:
            seen.append((Path(cmd[2]).name, cmd[cmd.index("--wav") + 1]))
            Path(cmd[cmd.index("--wav") + 1]).write_bytes(b"w")

    monkeypatch.setattr(b, "_run", fake_run)
    monkeypatch.setattr(b, "held_rms_db", lambda wav: -20.0)
    args = argparse.Namespace(
        ns4=Path("ns4"), programs_root=tmp_path, work=tmp_path / "w", skip_lle=True
    )
    row = b.measure("Program/Bank A/P.ns4p", args)
    work = tmp_path / "w" / "P"
    assert b.section_bits((work / "organ.ns4p").read_bytes()) == b.ORGAN_BIT
    assert b.section_bits((work / "piano.ns4p").read_bytes()) == b.PIANO_BIT
    assert b.section_bits((work / "organ_nofx.ns4p").read_bytes()) == b.ORGAN_BIT
    assert {n for n, _ in seen} == {"organ.ns4p", "organ_nofx.ns4p", "piano.ns4p"}
    assert row["def"] == 0.0 and row["host_dac"] is None


def test_listing_cache_accepts_an_old_bare_list(tmp_path, monkeypatch):
    import argparse
    import json

    ns4 = tmp_path / "ns4.exe"
    ns4.write_bytes(b"x")
    args = argparse.Namespace(ns4=ns4, programs_root=tmp_path)
    cache = tmp_path / "programs.json"
    cache.write_text(json.dumps([{"entry": "old"}]))  # shape of the first version
    monkeypatch.setattr(b, "list_programs", lambda *a: [{"entry": "new"}])
    assert b.load_listing(cache, args) == [{"entry": "new"}]
    assert json.loads(cache.read_text())["programs"] == [{"entry": "new"}]


def test_error_columns_use_the_organ_fx_off_renders():
    row = b.add_deltas(
        {
            "organ_def": -10.0,
            "organ_def_nofx": -13.0,
            "organ_chain": -20.0,
            "organ_chain_nofx": -24.0,
            "piano_def": -14.0,
            "piano_chain": -16.0,
            "host_dac": -30.0 - b.SWELL_BOOT_DB,
        }
    )
    assert row["lle_pchain"] == pytest.approx(-14.0)  # -30 - (-16)
    assert row["def_err"] == pytest.approx((-13.0 + 14.0) + 14.0)
    assert row["chain_err"] == pytest.approx((-24.0 + 16.0) + 14.0)
