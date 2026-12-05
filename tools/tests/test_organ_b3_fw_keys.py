"""Tests for tools/organ_b3_fw_keys.py (no ARM needed)."""

from __future__ import annotations

import organ_b3_fw_keys as k
import pytest


def test_footage_of_names_the_single_drawbar() -> None:
    assert k.footage_of("008000000") == 2
    assert k.footage_of("000000008") == 8
    with pytest.raises(ValueError):
        k.footage_of("888000000")


def run(j: int) -> list[tuple[int, int, int, str]]:
    return [(60, 0, 0, f"0x0{j}"), (60, 1, 10 + j, f"0x1{j}"), (60, 2, 36, "0xaa")]


def test_merge_keeps_footage_rows_and_one_percussion_row_set() -> None:
    lines = k.merge({j: run(j) for j in range(9)})
    assert lines[0] == "key,footage,window,index,delta_bits"
    assert "60,3,1,13,0x13" in lines and "60,0,0,0,0x00" in lines
    assert lines[-1] == "60,9,2,36,0xaa"
    assert sum(ln.startswith("60,9,") for ln in lines) == 1


def test_merge_rejects_missing_footages_and_differing_window_two() -> None:
    with pytest.raises(ValueError):
        k.merge({0: run(0)})
    runs = {j: run(j) for j in range(9)}
    runs[4] = [(60, 2, 36, "0xbb")]
    with pytest.raises(ValueError):
        k.merge(runs)
