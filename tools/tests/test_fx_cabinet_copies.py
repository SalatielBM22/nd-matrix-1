"""Tests for tools/fx_cabinet_copies.py: the short word comparison."""

import fx_cabinet_copies as cc
import pytest


def test_differing_counts_short_words_at_each_entry():
    a = bytes(range(16))
    b = bytes(4) + a[2:6] + bytes(4)
    assert cc.differing(a, 1, b, 2, 2) == 0
    assert cc.differing(a, 1, b, 1, 2) == 2


def test_a_short_image_is_refused():
    with pytest.raises(ValueError):
        cc.differing(bytes(4), 0, bytes(4), 1, 2)


def test_routine_b_of_the_pno_chip_is_the_leslie_row():
    assert cc.ROUTINES["cabinet B"][3] == 0x1237F8
