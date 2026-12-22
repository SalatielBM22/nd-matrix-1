"""Tests of the Bass table helpers: the `G` law, the 3rd harmonic rows and the voice word delta."""

import organ_b3_fw_keys as fk
import organ_bass_state as st
import organ_bass_voice as bv
import pytest


def test_g_law_stops_halving_after_three_steps():
    # the ARM ascending run: S = 2.127519 ends at G = 0.953440 (not 0.945470)
    assert st.phi(2.127519) == pytest.approx(0.953440, abs=1e-6)
    assert st.phi_inv(st.phi(2.3)) == pytest.approx(2.3)


def test_third_rows_keep_window_two_only_as_footage_ten():
    rows = [(60, 1, 3, "0x1"), (60, 2, 43, "0x2")]
    assert fk.third_rows(rows) == ["60,10,2,43,0x2"]


def test_delta_lists_the_changed_words_and_rejects_other_keys():
    base = "key,words\n60,1 2 3\n"
    assert bv.delta_lines(base, "key,words\n60,1 9 3\n") == ["key,word,value", "60,1,9"]
    with pytest.raises(ValueError):
        bv.delta_lines(base, "key,words\n61,1 2 3\n")
