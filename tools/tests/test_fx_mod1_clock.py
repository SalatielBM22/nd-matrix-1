"""Tests for `fx_mod1_clock` (no firmware needed)."""

import fx_mod1_clock as mc
import pytest


def test_the_committed_golden_contexts_parse():
    for name, _, _, golden, const, *_ in mc.ROUTINES:
        words = mc.rust_words(mc.FX_DIR / golden, const)
        assert len(words) >= 32, name
    with pytest.raises(ValueError, match="NOPE"):
        mc.rust_words(mc.FX_DIR / "tests_apan_golden.rs", "NOPE")


def test_the_context_points_at_the_clock_word_with_the_multiplier():
    ctx = mc.context([0] * 37, -0x1D, -0x1C, 4)
    assert ctx[-0x1D + 0x20] == mc.CLOCK
    assert ctx[-0x1C + 0x20] == mc.N
    assert ctx[4 + 0x20] == 2


def test_every_call_moves_the_clock_and_only_the_first_loads_the_context():
    cases = mc.cases([7] * 32, list(range(8 * mc.CALLS)))
    assert len({c[mc.CLOCK] for c in cases}) == mc.CALLS
    assert all(c[mc.CLOCK] != c[mc.CLOCK + 1] for c in cases)
    assert mc.CTX - 0x20 in cases[0]
    assert mc.CTX - 0x20 not in cases[1]


def test_the_golden_file_carries_its_own_shape_test():
    text = mc.rust_golden({"PAN": ([1], [2], [3])})
    assert "pub const PAN_OUT: [u32; 1]" in text
    assert "#[test]" in text
    assert text.endswith("}\n")
