import csv
import struct

import numpy as np
import organ_level_census as o
import pytest


def wavf(x: np.ndarray, rate: int) -> bytes:
    pcm = np.repeat(x[:, None], 2, axis=1).astype("<f4").tobytes()
    fmt = struct.pack("<HHIIHH", 3, 2, rate, rate * 8, 8, 32)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
    return b"RIFF" + struct.pack("<I", len(body)) + body


def tone(rate: int, on: float, amp: float, secs: float = 0.5) -> np.ndarray:
    t = np.arange(int(rate * secs)) / rate
    return np.where(t >= on, amp * np.sin(2 * np.pi * 200.0 * t), 0.0)


def test_held_rms_is_the_window_after_the_first_sound_at_any_rate():
    # A 0.2 amplitude sine has RMS 0.2 / sqrt(2) = -16.99 dBFS, wherever the key is.
    for rate, on in ((48000, 0.0), (43402, 0.0625)):
        got = o.held_rms_db(wavf(tone(rate, on, 0.2), rate))
        assert got == pytest.approx(-16.99, abs=0.1)


def test_held_rms_of_silence_is_none():
    assert o.held_rms_db(wavf(np.zeros(4800), 48000)) is None


def test_engine_of_reads_the_organ_layer_model_not_other_models():
    info = {"synth": {"filter_model": "Lp24"}, "organ": {"model": "Vox", "model_b": "B3"}}
    assert o.engine_of(info) == "Vox"
    assert o.engine_of({"piano": {}}) == "unknown"


def test_pno1_programs_keeps_only_the_pno_lane_taps(tmp_path):
    p = tmp_path / "c.csv"
    with p.open("w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["entry", "tap"])
        w.writerows([["a.ns4p", "pno1"], ["b.ns4p", "smp"], ["c.ns4p", "pno1"]])
    assert o.pno1_programs(p) == ["a.ns4p", "c.ns4p"]


def test_swell_boot_is_the_pedal_100_word_under_neutral():
    assert o.SWELL_BOOT_DB == pytest.approx(4.154, abs=0.001)


def test_add_deltas_is_native_minus_lle_host_and_swell_corrected():
    row = o.add_deltas(
        {
            "chain": -30.0,
            "chain_nofx": -31.0,
            "lane": -34.0,
            "def": -20.0,
            "host_dac": -40.0,
            "tone": None,
        }
    )
    assert row["chain_minus_dac"] == 10.0
    assert row["chain_nofx_minus_dac"] == 9.0
    assert row["chain_nofx_swell_minus_dac"] == pytest.approx(9.0 - o.SWELL_BOOT_DB)
    assert row["def_minus_dac"] == 20.0
    assert row["tone_minus_dac"] is None
    assert row["def_minus_chain"] == 10.0
    assert o.add_deltas({"chain_nofx": -31.0})["chain_nofx_swell_minus_dac"] is None


def test_summarize_groups_by_engine_and_skips_missing_values():
    rows = [
        {"engine": "B3", "chain_minus_dac": 4.0},
        {"engine": "B3", "chain_minus_dac": 6.0},
        {"engine": "Vox", "chain_minus_dac": None},
    ]
    s = o.summarize(rows)
    assert s["B3"]["programs"] == 2
    assert s["B3"]["chain_minus_dac"] == {"n": 2, "mean": 5.0, "median": 5.0, "sd": 1.0}
    assert s["Vox"]["chain_minus_dac"]["n"] == 0


def test_lle_env_plain_run_sets_nothing_and_the_install_run_sets_the_four_variables():
    assert o.lle_env(True) == {}
    env = o.lle_env(False)
    assert env["NS4_LLE_FX_INSTALL"] == "1000,25" and len(env) == 4


def test_lane_to_dac_is_the_fx_output_path_word():
    assert o.LANE_TO_DAC_DB == pytest.approx(-8.561, abs=1e-3)


def test_the_default_lle_run_is_long_enough_for_the_boot_swell_to_settle():
    # 9,000 ticks read the Vox lane 1.5 dB low (-34.97 against -33.48 dBFS at 12,000 ticks)
    assert o.LLE_TICKS >= o.SWELL_SETTLED_TICKS == 12000
