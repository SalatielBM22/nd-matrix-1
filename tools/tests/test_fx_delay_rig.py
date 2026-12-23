"""Pure parts of `tools/fx_delay_rig.py`."""

import fx_delay_rig as rig


def test_word_and_float_round_trip():
    assert rig.word_f32(0x3F80_0000) == 1.0
    assert rig.word_f32(0x1_BF80_0000) == -1.0
    assert rig.as_f32(0.1) != 0.1


def test_boot_words_keeps_the_window_below_the_state():
    script = "0 0x100 0x1\n0 0xff 0x2\n0 0xbf 0x3\n0 0xc0 0x4\n\n"
    assert rig.boot_words(script, 0x100) == {0xFF: 0x2, 0xC0: 0x4}
    assert rig.boot_words(script, 0x100, below=1) == {0xFF: 0x2}


def test_alone_writes_routine_state_and_link():
    assert rig.alone(0x1234, 0xC000) == [
        (rig.RECORD, 0x1234),
        (rig.RECORD + 2, 0xC000),
        (rig.RECORD + 3, rig.END_LINK),
    ]


def test_relative_rms():
    assert rig.relative_rms([1.0, 1.0], [1.0, 1.0]) == 0.0
    assert abs(rig.relative_rms([1.1], [1.0]) - 0.1) < 1e-9


def test_a_silent_reference_never_passes():
    assert rig.relative_rms([1.0], [0.0]) == float("inf")
    assert rig.relative_rms([0.0], [0.0]) == float("inf")


def test_the_line_keeps_eleven_fraction_bits():
    assert rig.stored(0.5) == 0.5
    assert rig.stored(0.255) != 0.255
    assert abs(rig.stored(0.255) - 0.255) < 0.255 * 2**-12
