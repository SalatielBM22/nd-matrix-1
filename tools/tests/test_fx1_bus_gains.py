"""Tests for tools/fx1_bus_gains.py (row addresses and table maths, no oracle needed)."""

import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import fx1_bus_gains as t  # noqa: E402


def test_row_words_are_the_left_and_right_targets_of_each_record():
    pokes = dict(t.row_pokes({0: 1.14, 7: 3.25}))
    assert pokes == {0xC2781: 1.14, 0xC2782: 1.14, 0xC27EA: 3.25, 0xC27EB: 3.25}


def test_bus_gain_is_the_product_of_the_two_rows_that_share_a_bus():
    assert t.bus_gain("synth_a") == 0.25 * 3.25
    assert t.bus_gain("synth_c") == 0.25 * 3.25
    assert math.isclose(t.bus_gain("smp_a"), 1.14 * 2.5)


def test_dac_gain_doubles_the_master_scaled_bus():
    g = t.dac_gain("synth_a")
    assert math.isclose(g, 2 * 0.8125 * t.MASTER_GAIN)
    assert abs(20 * math.log10(g) - -10.37) < 0.02


def test_smp_pairs_carry_their_mix_weight_and_the_weights_sum_to_one():
    assert abs(t.SMP_MIX["smp_a"] + t.SMP_MIX["smp_b"] - 1.0) < 0.002
    assert math.isclose(t.dac_gain("smp_a"), 2 * 2.85 * 0.7211 * t.MASTER_GAIN)


def test_format_row_prints_gain_and_db():
    assert (
        t.format_row("x", 0.8125, 0.5) == "x        bus 0.8125 ( -1.80 dB)  out 0.5000 ( -6.02 dB)"
    )


def test_a_bus_word_that_reads_zero_is_printed_without_a_db_value():
    assert t.format_row("smp_b", 0.0, -0.149) == (
        "smp_b    bus 0.0000 (   n/a)  out -0.1490 (-16.54 dB)"
    )


def test_boot_log_rows_takes_the_last_left_target_of_each_fx_record():
    def line(chip, dm, value, core=1):
        word = hex(t.fip.f32_bits(value))
        return json.dumps({"chip": chip, "core": core, "dm": hex(dm), "w2": word})

    lines = [
        line("FX", 0xC2781, 0.5),
        line("FX", 0xC2781, 1.14),
        line("PNO", 0xC2790, 9.0),
        line("FX", 0xC27EA, 0.93175),
        line("FX", 0xC27EA, 1.0, core=2),
        line("FX", 0xC2783, 7.0),
        "",
    ]
    assert t.boot_log_rows(lines) == {0: 1.14, 7: 0.93175}
