import json
import struct
from pathlib import Path

import lle_parity_census as c
import numpy as np
import pytest

LOG = """world: C:/tmp/census/b3
pno-key@12000 fx1   driven hash=72fa227217eaa2dd frames=21700 nonfinite=0 peak=3c790800 first=2718
pno-key@12000 fx2   silent hash=98a3ed122d14eda5 frames=21700 nonfinite=0 peak=00000000 first=-
pno-key@12000 host  driven hash=72fa227217eaa2dd frames=21700 nonfinite=0 peak=3c790800 first=2718
pno-key@12000 pno1  driven hash=8bcab2af6ce102c5 frames=21700 nonfinite=0 peak=3dcd545e first=2714
pno-key@12000 pno1  posts=30107 after-pass-2=7642 last-pass=10796
wrote pins
"""


def wavf(x: np.ndarray, rate: int) -> bytes:
    pcm = np.repeat(x[:, None], 2, axis=1).astype("<f4").tobytes()
    fmt = struct.pack("<HHIIHH", 3, 2, rate, rate * 8, 8, 32)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
    return b"RIFF" + struct.pack("<I", len(body)) + body


def tone(rate: float, secs: float, on: float, amp: float, f0: float = 200.0) -> np.ndarray:
    t = np.arange(int(rate * secs)) / rate
    u = t - on
    return amp * np.sin(2 * np.pi * f0 * u) * np.clip(u / 0.005, 0.0, 1.0)


def test_the_golden_log_gives_one_row_per_chip_and_ignores_post_lines():
    rows = c.parse_golden_log(LOG)
    assert set(rows) == {"fx1", "fx2", "host", "pno1"}
    assert rows["host"]["state"] == "driven"
    assert rows["fx2"]["state"] == "silent"
    assert rows["pno1"]["first"] == 2714
    assert rows["fx2"]["first"] is None


def test_the_hex_peak_is_the_float_bits_and_zero_is_minus_infinity_db():
    assert c.peak_from_hex("3f800000") == 1.0
    assert c.peak_db(c.peak_from_hex("3f800000")) == pytest.approx(0.0)
    assert c.peak_db(c.peak_from_hex("3dcd545e")) == pytest.approx(
        -20 * np.log10(1 / 0.1004), abs=0.05
    )
    assert c.peak_db(0.0) is None


def test_ticks_to_seconds_use_the_24000_ticks_per_second_clock_and_the_golden_script():
    assert c.note_times_s(12000) == (0.0625, 0.3125)
    assert c.note_times_s(6000) == (0.03125, 0.15625)


def test_a_silent_lle_host_is_a_gap_with_no_comparison():
    rows = c.parse_golden_log(
        LOG.replace("3c790800", "00000000").replace("driven hash=72f", "silent hash=72f")
    )
    verdict = c.lane_verdict(rows, native_peak_db=-8.0)
    assert verdict["host_audible"] is False
    assert verdict["compare"] is False


def test_the_verdict_names_the_last_audible_stage_when_the_host_is_silent():
    log = LOG.replace("fx1   driven", "fx1   silent").replace("3c790800", "00000000", 2)
    verdict = c.lane_verdict(c.parse_golden_log(log), native_peak_db=-8.0)
    assert verdict["host_audible"] is False
    assert verdict["last_audible"] == "pno1"


def test_a_row_reports_the_level_gap_of_the_lle_against_the_native_render(tmp_path):
    core = tone(48000, 0.5, 0.0, 0.4)
    lle = tone(43402.34375, 0.5, 0.0, 0.04)
    cw, lw = tmp_path / "core.wav", tmp_path / "lle.wav"
    cw.write_bytes(wavf(core, 48000))
    lw.write_bytes(wavf(lle, 43402))
    rep = c.compare_files(cw, lw, lle_on=0.0, lle_off=None, core_off=None, f0=200.0)
    assert rep["level_diff_db"]["rms_db"] == pytest.approx(-20.0, abs=0.5)
    assert rep["shape_mean_abs_db"] < 1.0


def test_comparing_with_a_silent_file_returns_the_error_and_no_numbers(tmp_path):
    cw, lw = tmp_path / "core.wav", tmp_path / "lle.wav"
    cw.write_bytes(wavf(tone(48000, 0.5, 0.0, 0.4), 48000))
    lw.write_bytes(wavf(np.zeros(20000), 43402))
    rep = c.compare_files(cw, lw, lle_on=0.0, lle_off=None, core_off=None, f0=None)
    assert "error" in rep
    assert "level_diff_db" not in rep


def test_the_golden_command_names_the_scenario_ticks_and_the_wav_dir(tmp_path):
    cmd = c.golden_command(
        "lle_golden", tmp_path / "w", "smp-key", 6000, tmp_path / "w" / "wav_plain"
    )
    assert cmd[:3] == ["lle_golden", "--dir", str(tmp_path / "w")]
    assert "--scenario" in cmd and cmd[cmd.index("--scenario") + 1] == "smp-key"
    assert cmd[cmd.index("--ticks") + 1] == "6000"
    assert "--write" in cmd and "--wav" in cmd


def test_the_lane_table_has_unique_ids_and_known_scenarios():
    ids = [lane["id"] for lane in c.LANES]
    assert len(ids) == len(set(ids))
    assert {lane["scenario"] for lane in c.LANES} <= {"pno-key", "smp-key", "sy-key"}
    assert all(lane["entry"].endswith(".ns4p") for lane in c.LANES)


FX_CSV = """family,case,port,engine_null_db,parity_null_db
comp,amt32-slow,compressor,-12.4,-326.0
comp,amt127-slow,compressor,-4.1,-47.7
eq,bass+12,eq,-18.2,-323.9
eq,treble-12,eq,-7.7,-314.5
"""


def test_the_fx_null_csv_is_summarised_per_family_with_the_worst_default_case():
    s = c.fx_null_summary(FX_CSV)
    assert s["comp"]["cases"] == 2
    assert s["comp"]["engine_db"] == [-12.4, -4.1]
    assert s["comp"]["parity_db"] == [-326.0, -47.7]
    assert s["comp"]["worst_parity_case"] == "amt127-slow"
    assert s["eq"]["parity_db"] == [-323.9, -314.5]


def test_the_tilt_of_a_comparison_is_reported(tmp_path):
    cw, lw = tmp_path / "core.wav", tmp_path / "lle.wav"
    cw.write_bytes(wavf(tone(48000, 0.5, 0.0, 0.4), 48000))
    lw.write_bytes(wavf(tone(43402.34375, 0.5, 0.0, 0.04), 43402))
    rep = c.compare_files(cw, lw, lle_on=0.0, lle_off=None, core_off=None, f0=None)
    assert "shape_tilt_db_oct" in rep


def test_route_stand_ins_run_only_for_organ_lanes():
    by_id = {lane["id"]: lane for lane in c.LANES}
    assert c.run_tags(by_id["organ_b3"], True) == ("plain", "route")
    assert c.run_tags(by_id["organ_b3"], False) == ("plain",)
    for lane_id in ("piano", "synth_smooth", "sample_a", "sample_bc"):
        assert c.run_tags(by_id[lane_id], True) == ("plain",)


def test_the_native_hold_matches_the_lle_note_length_of_every_lane():
    # 12,000 ticks: on at 1/8, off at 5/8 -> 0.25 s -> 12,000 frames at 48 kHz
    assert c.native_hold_frames(12000) == 12000
    # the piano runs 6,000 ticks -> 0.125 s, so the native note must end there too
    assert c.native_hold_frames(6000) == 6000


def test_the_render_command_holds_the_note_as_long_as_the_lle_run(tmp_path):
    lane = next(x for x in c.LANES if x["id"] == "piano")
    cmd = c.native_render_command(Path("ns4"), lane, "BK", tmp_path / "x.wav", [])
    assert cmd[cmd.index("--hold") + 1] == "6000"
    assert cmd[cmd.index("--frames") + 1] == "24000"


def _raw_row():
    return {
        "lane": "x",
        "engine": "organ B3",
        "program": "P",
        "scenario": "pno-key",
        "ticks": 12000,
        "tag": "route",
        "host_audible": True,
        "last_audible": "host",
        "chips_audible": ["pno1", "host"],
        "host_peak_dbfs": -36.44,
        "native_peak_dbfs": -9.71,
        "compare_host": {"def": {"held_rms_diff_db": -23.34}},
        "compare_lane": {
            "def": {
                "held_rms_diff_db": -6.84,
                "shape_mean_abs_db": 14.14,
                "bands_db_diff": {"high": -40.46},
            }
        },
        "chips": {"fx1": {"state": "driven", "peak_dbfs": -36.44, "first_frame": 2718}},
    }


def test_a_table_row_is_written_in_the_committed_format():
    row = c.committed_row(_raw_row())
    assert row["config"] == "route" and "tag" not in row
    assert row["last_audible_stage"] == "host"
    assert row["lle_host_peak_dbfs"] == -36.4
    assert row["native_minus_lle_held_rms_db"]["host_default"] == 23.3
    assert row["native_minus_lle_held_rms_db"]["lane_firmware_all"] is None
    assert row["shape_mean_abs_db_lane_default"] == 14.1
    assert row["lle_minus_native_bands_db_lane_default"] == {"high": -40.5}
    assert row["chips"]["fx1"]["peak_dbfs"] == -36.4


def test_write_table_emits_schema_checked_base_and_note(tmp_path):
    out = tmp_path / "t.json"
    c.write_table(out, [_raw_row()], {"mod1": {}}, checked="2026-12-20", base="main @ abc")
    doc = json.loads(out.read_text())
    assert doc["schema"] == 1 and doc["checked"] == "2026-12-20" and doc["base"] == "main @ abc"
    assert "native render minus LLE" in doc["note"]
    assert doc["lanes"][0]["config"] == "route" and doc["fx_null"] == {"mod1": {}}


def test_a_rerun_clears_the_wavs_of_chips_that_no_longer_sound(tmp_path):
    wav_dir = tmp_path / "wav_plain"
    wav_dir.mkdir()
    (wav_dir / "pno-key_12000_pno1.wav").write_bytes(b"stale")
    out = c.fresh_dir(wav_dir)
    assert out == wav_dir and wav_dir.is_dir() and list(wav_dir.iterdir()) == []
    assert c.fresh_dir(tmp_path / "new").is_dir()
