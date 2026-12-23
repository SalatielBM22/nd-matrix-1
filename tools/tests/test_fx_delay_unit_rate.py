"""Pure helpers of `tools/fx_delay_unit_rate.py` (the probe needs the local ARM images)."""

from __future__ import annotations

import fx_delay_unit_rate as probe
import pytest


def test_the_flag_byte_halves_the_sample_count() -> None:
    assert probe.samples(2_283_068, 0) == 35_672
    assert probe.samples(2_283_068, 1) == 17_836


def test_rates_are_the_frame_rate_and_twice_it() -> None:
    assert probe.rate_hz(2_283_068, 1) == pytest.approx(43_402, abs=3)
    assert probe.rate_hz(2_283_068, 0) == pytest.approx(86_805, abs=6)


def test_every_engine_type_is_probed() -> None:
    assert set(probe.UNITS.values()) == {"synth", "organ", "piano"}
