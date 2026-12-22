import lle_native_fx as f
import numpy as np

RATE = 48_000


def tone(hz, gain=1.0):
    t = np.arange(RATE // 2) / RATE
    x = gain * np.sin(2 * np.pi * hz * t)
    return np.stack([x, x], axis=1)


def test_level_does_not_count_and_colour_does():
    assert f.spectrum_gap(tone(440), tone(440, 0.1), RATE) < 0.01
    assert f.spectrum_gap(tone(440), tone(2000), RATE) > 10


def test_tail_and_width():
    x = tone(440)
    x[int(f.OFF_S * RATE) :] *= 0.1
    assert abs(f.tail_db(x, RATE) + 20) < 0.5
    assert f.width(x, RATE) > 0.999
