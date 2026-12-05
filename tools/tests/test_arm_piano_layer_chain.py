"""Unit tests for tools/arm_piano_layer_chain.py (pure law and tables, no firmware)."""

from __future__ import annotations

import arm_piano_layer_chain as chain
import pytest


def test_expected_sent_is_the_squared_level_times_the_scale_cell() -> None:
    assert chain.expected_sent(127) == 1.0
    assert chain.expected_sent(127, reverb_global=True) == 2.5
    assert chain.expected_sent(0) == pytest.approx(-0.05, abs=1e-8)
    assert chain.expected_sent(0, reverb_global=True) == pytest.approx(-0.125, abs=1e-8)
    assert chain.expected_sent(64) == pytest.approx(0.2539525, rel=1e-6)
    assert chain.expected_sent(100, reverb_global=True) == pytest.approx(1.5500031, rel=1e-6)


def test_native_gain_matches_the_firmware_word_for_every_level() -> None:
    for v in chain.LEVELS:
        word = chain.firmware_effective_gain(chain.expected_sent(v))
        assert chain.native_gain(v) == pytest.approx(word, abs=1e-6)


def test_a_negative_word_mutes() -> None:
    assert chain.firmware_effective_gain(-0.05) == 0.0
    assert chain.firmware_effective_gain(0.5) == 0.5


def test_layers_name_one_fx_core_each_and_distinct_words() -> None:
    (a, b) = chain.LAYERS
    assert (a[5], a[6]) == ("FX", 1) and (b[5], b[6]) == ("FX", 2)
    assert set(a[7]).isdisjoint(b[7])
    assert {a[3], b[3]} == {0xB7, 0xB8}


def test_f32_rounds_to_single_precision() -> None:
    assert chain.f32(0.1) != 0.1
    assert chain.f32(0.5) == 0.5
