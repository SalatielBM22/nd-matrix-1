"""Pure parts of `tools/fx_delay_space.py`."""

import fx_delay_space as fs


def test_delays_come_from_the_offset_differences():
    assert fs.delays([-228, -784, -1224, -1568]) == list(fs.DELAYS[0])
    assert fs.delays([-122, -410, -624, -784]) == [n // 2 for n in fs.DELAYS[1]]


def test_the_line_keeps_eleven_fraction_bits():
    assert fs.stored(0.5) == 0.5
    assert fs.stored(0.255) != 0.255
    assert abs(fs.stored(0.255) - 0.255) < 0.255 * 2**-12


def test_an_all_pass_echoes_after_its_delay():
    out = fs.all_pass([1.0, 0.0, 0.0, 0.0, 0.0], 3)
    g = fs.as_f32(fs.G)
    assert out[:3] == [g, 0.0, 0.0]
    assert abs(out[3] - (1 - g * g)) < 2e-4


def test_the_model_starts_with_the_gain_of_four_all_passes():
    g = fs.G
    first = fs.model([[1.0], [1.0]], 11)
    assert [round(c[0], 5) for c in first] == [round(g**4, 5)] * 2
    assert round(fs.model([[1.0], [0.0]], 10)[0][0], 5) == round(0.707 * (g**4 + 1), 5)


def test_relative_rms():
    assert fs.relative_rms([1.0, 1.0], [1.0, 1.0]) == 0.0
    assert fs.relative_rms([1.1], [1.0]) - 0.1 < 1e-9
    assert fs.relative_rms([1.0], [0.0]) == 0.0
