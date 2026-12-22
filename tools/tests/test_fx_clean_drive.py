"""Tests for `fx_clean_drive` (no firmware needed)."""

import fx_clean_drive as cd


def test_context_places_the_words_below_the_context_pointer():
    words = cd.context(0.5, 0.25, 1)
    assert words[cd.CTX_BASE - 0x20] == cd.bits(0.5)
    assert words[cd.CTX_BASE - 0x1F] == words[cd.CTX_BASE - 0x1E] == cd.bits(0.25)
    assert words[cd.CTX_BASE - 0x10] == cd.bits(128.0)
    assert words[cd.CTX_BASE - 0x0B] == 1
    assert all(words[cd.CTX_BASE + off] == 0 for off in range(-0x1B, -0x17))


def test_inputs_hold_two_stereo_frames_per_loop():
    for loops in (1, 2):
        assert len(cd.inputs(loops, 0.5)) == cd.CALLS * 4 * loops


def test_the_golden_file_has_one_pair_of_arrays_per_case():
    results = {name: ([1, 2], [3, 4]) for name, *_ in cd.CASES}
    text = cd.rust_golden(results)
    for name, *_ in cd.CASES:
        assert f"pub const {name}_IN: [u32; 2]" in text
        assert f"pub const {name}_OUT: [u32; 2]" in text
    assert "#[test]" in text
    assert text.endswith("}\n")
