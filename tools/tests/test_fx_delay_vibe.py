"""Pure parts of `tools/fx_delay_vibe.py`."""

import fx_delay_vibe as fv

WIRE = (0, 0, 0, 0)  # zero sweep gain, centre and damping


def test_the_depth_follows_the_feedback():
    assert [fv.depth(v) for v in (0, 64, 127)] == [70, 54, 40]


def test_the_sweep_is_a_clipped_squared_ramp():
    assert fv.lfo(0) == -1.0
    assert fv.lfo(0x7FFF_FFFF) == fv.lfo(0x8000_0000) == 1.0
    assert fv.lfo(0x4000_0000) == fv.lfo(0xC000_0000)
    assert -1.0 < fv.lfo(0x4000_0000) < 0.0


def test_zero_words_leave_the_signal():
    signal = [[0.5, -0.25, 0.125], [0.1, 0.2, 0.3]]
    out = fv.model(signal, 4, 0, WIRE)
    assert [[round(x, 6) for x in ch] for ch in out] == signal


def test_a_section_is_an_all_pass():
    state = [0.0, 0.0]
    energy = sum(fv.section(1.0 if i == 0 else 0.0, state, 0.3, 1.4) ** 2 for i in range(600))
    assert abs(energy - 1.0) < 0.2


def test_only_the_variation_splits_the_channels():
    signal = [[0.5] + [0.0] * 63] * 2
    same = fv.model(signal, 4, 0, fv.STATIC[4], per_call=2)
    apart = fv.model(signal, 5, 0, fv.STATIC[4], per_call=2)
    assert same[0] == same[1]
    assert apart[0] != apart[1]


def test_relative_rms():
    assert fv.relative_rms([1.0, 1.0], [1.0, 1.0]) == 0.0
    assert fv.relative_rms([1.0], [0.0]) == 0.0
