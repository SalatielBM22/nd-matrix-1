"""Pure helpers of `tools/fx_mod_call_rate.py` (the oracle runs need the local FX image)."""

from __future__ import annotations

import fx_mod_call_rate as rate
import numpy as np
import pytest


def _dumps(offset: int, values: list[int]) -> list[list[int]]:
    out = []
    for v in values:
        d = [0] * rate.WORDS
        d[rate.BELOW + offset] = v
        out.append(d)
    return out


def test_phase_advance_is_the_constant_step_of_the_word_and_wraps() -> None:
    assert rate.phase_advance(_dumps(-31, [10, 0x10_320A, 0x20_640A]), -31) == 0x10_3200
    assert rate.phase_advance(_dumps(5, [0xFFFF_FFFF, 1, 3]), 5) == 2
    with pytest.raises(ValueError, match="constant"):
        rate.phase_advance(_dumps(-31, [0, 1, 3]), -31)


def test_call_frames_keeps_the_first_two_frames_of_every_pass() -> None:
    x = np.arange(22, dtype=np.float32).reshape(11, 2)
    got = rate.call_frames(x)
    assert got[:, 0].tolist() == [0.0, 2.0, 8.0, 10.0]
    assert got.shape == (4, 2)


def test_null_db_ignores_the_gain_and_measures_the_residual() -> None:
    y = np.sin(np.arange(1000) * 0.1)[:, None]
    assert rate.null_db(0.1866 * y, y) < -250
    noisy = 0.5 * y + 0.0005 * np.cos(np.arange(1000) * 1.7)[:, None]
    assert rate.null_db(noisy, y) == pytest.approx(-60, abs=0.5)


def test_every_stage_is_listed_once_with_a_phase_word_inside_the_dump() -> None:
    keys = [(slot, ty) for slot, ty, _, _ in rate.STAGES]
    assert keys == [(1, t) for t in range(4)] + [(2, t) for t in range(12)]
    assert all(-rate.BELOW <= phase < rate.WORDS - rate.BELOW for *_, phase in rate.STAGES)
