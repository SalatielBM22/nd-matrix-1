import b3_flip_table as t
import numpy as np
import pytest

RATE = 48000


def sine(hz: float, amp: float, secs: float = 0.4) -> np.ndarray:
    return amp * np.sin(2 * np.pi * hz * np.arange(int(RATE * secs)) / RATE)


def test_silence_has_no_metrics():
    assert t.held_metrics(np.zeros(RATE), RATE, False) is None


def test_level_and_share_of_a_low_sine():
    level, share = t.held_metrics(sine(262.0, 0.1), RATE, False)
    assert level == pytest.approx(20 * np.log10(0.1 / np.sqrt(2)), abs=0.1)
    assert share < -60.0, "a 262 Hz tone has no 2-8 kHz energy"


def test_share_of_a_high_sine_is_near_zero_db():
    assert t.held_metrics(sine(3000.0, 0.1), RATE, False)[1] > -1.0


def test_lle_level_adds_the_dac_offset_and_skips_the_leading_silence():
    x = np.concatenate([np.zeros(2400), sine(262.0, 0.1)])
    native = t.held_metrics(sine(262.0, 0.1), RATE, False)[0]
    assert t.held_metrics(x, RATE, True)[0] == pytest.approx(native + t.DAC_OFFSET_DB, abs=0.1)


def test_summarize_means_and_skips_rows_without_an_lle():
    rows = [
        {"lle_level": "-20", "lle_share": "-50", "v_level": "-22", "v_share": "-40"},
        {"lle_level": "-20", "lle_share": "-50", "v_level": "-18", "v_share": "-60"},
        {"lle_level": "", "lle_share": "", "v_level": "0", "v_share": "0"},
    ]
    s = t.summarize(rows, "v")
    assert s["n"] == 2 and s["level_mean"] == 0.0 and s["level_mae"] == 2.0
    assert s["share_mean"] == 0.0 and s["share_mae"] == 10.0


def test_the_variants_name_the_k_and_tail_switches():
    assert t.VARIANTS["b3w_les_tail_k"][1] is True
    assert "--organ-level" in t.VARIANTS["b3w_les_tail_k"][0]
    assert t.VARIANTS["b3w_les_tail"][0][-2:] == ["--organ-level", "legacy"]
    assert t.VARIANTS["default"] == ([], False)
    # D225: the pre-flip default is the opt-out, the default itself is B3Wheels + K
    assert t.VARIANTS["legacy_b3"] == (["--legacy-b3"], False)
