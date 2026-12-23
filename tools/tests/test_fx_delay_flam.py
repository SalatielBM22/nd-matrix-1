"""Pure parts of `tools/fx_delay_flam.py`."""

import fx_delay_flam as ff


def test_the_tap_offset_gives_the_delay_in_frames():
    assert ff.delay_frames(0xFFFF_F8FC) == 3590
    assert ff.delay_frames(0xFFFF_F1F8) == 7182
    assert ff.delay_frames(0xFFFF_FC7E) == 1794


def test_both_units_delay_by_the_same_time():
    synth, piano = ff.FRAMES[0], ff.FRAMES[4]
    assert all(abs(s - 2 * p) <= 2 for s, p in zip(synth, piano))
    assert abs(synth[0] / 86_804.69 - 0.0414) < 5e-5


def test_the_model_delays_the_channel_through_the_16_bit_line():
    late = ff.FRAMES[0][0]
    x = [0.255] + [0.0] * (late + 4)
    y = ff.model(x, 8)
    assert len(y) == len(x)
    assert y[:late] == [0.0] * late
    assert y[late] == ff.stored(0.255) != 0.255
    assert ff.model(x, 9) == [0.0] * len(x)
