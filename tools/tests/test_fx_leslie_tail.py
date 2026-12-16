"""Tests for tools/fx_leslie_tail.py: the two coefficient runs of the boot log."""

import fx_leslie_tail as lt


def test_the_runs_are_left_then_right_with_missing_words_as_zero():
    boot = {lt.LEFT: 1, lt.LEFT + lt.TAPS - 1: 2, lt.RIGHT: 3, lt.RIGHT + lt.TAPS: 9}
    w = lt.tail_words(boot)
    assert len(w) == 2 * lt.TAPS
    assert (w[0], w[lt.TAPS - 1], w[lt.TAPS], w[-1]) == (1, 2, 3, 0)
    assert 9 not in w, "the word past the right run is not part of it"
