import struct

import fx_delay_fb_words as w


def test_poles_reproduce_captured_arm_words() -> None:
    """Synth unit words at `kDlyFbkAmt` 100, Band-pass, and Bypass."""
    a1, a2 = w.poles(3, 100, w.SYNTH_RATE)
    assert w.ulp(a1, w.value(0x3F7DDC72)) <= 2
    assert w.ulp(a2, w.value(0xBF5F2249)) <= 2
    a1, a2 = w.poles(0, 0, w.SYNTH_RATE / 2)
    assert w.ulp(a1, w.value(0x3F7FA132)) <= 2
    assert w.ulp(a2, w.value(0x3E9E932F)) <= 2


def test_piano_and_organ_units_are_probed_at_half_rate() -> None:
    rates = {kind: rate for kind, rate, _ in w.UNITS.values()}
    assert rates == {"synth": w.SYNTH_RATE, "organ": w.SYNTH_RATE / 2, "piano": w.SYNTH_RATE / 2}


def test_only_the_organ_matrix_mismatch_is_tolerated() -> None:
    assert w.matrix_failures("organ", 5) == 0
    assert w.matrix_failures("synth", 5) == w.matrix_failures("piano", 5) == 5


def test_matrix_and_bits() -> None:
    assert w.matrix(False, 32, 127) == (0.25, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0)
    assert w.matrix(True, 127, 0) == (0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 1.0)
    assert w.bits(1.0) == struct.unpack("<I", b"\x00\x00\x80\x3f")[0]


def test_failures_flags_each_kind_of_mismatch() -> None:
    good = {0: list(w.RESPONSE_WORDS[0]), 1: list(w.RESPONSE_WORDS[1])}
    assert w.failures(w.MAX_ULP, 0, good) == []
    assert len(w.failures(w.MAX_ULP + 1, 1, {1: good[0]})) == 3
