"""Pure parts of `tools/fx_delay_chorus.py`."""

import fx_delay_chorus as fc


def test_amount_falls_to_32_with_feedback():
    assert [fc.amount(6, fb) for fb in (0, 1, 64, 96, 127)] == [64, 63, 47, 39, 32]
    assert [fc.amount(7, fb) for fb in (0, 1, 64, 96, 127)] == [100, 99, 65, 48, 32]


def test_chorus_state_is_read_from_the_record():
    words = {0xB63EE: 0x1208AF, 0xB63F0: 0xC1D0A, 0xB63F6: 0x123798, 0xB63F8: 0xC23F4}
    assert fc.chorus_state(words) == 0xC23F4
    assert fc.chorus_state({0xB63EE: 0x1208AF}) is None


def test_context_and_differences():
    delay = fc.context({0x1000 - 0x20: 1, 0x1001: 2, 0x2000: 3}, 0x1000)
    assert delay == {-0x20: 1, 1: 2}
    assert fc.differences(delay, {-0x20: 1, 1: 2, 5: 9}) == []
    assert fc.differences(delay, {-0x20: 1}) == [1]
    assert fc.differences(delay, {-0x20: 7, 1: 2}) == [-0x20]


def test_bursts_end():
    assert fc.bursts_end([0.0, 0.0]) == 0
    assert fc.bursts_end([]) == 0
    assert fc.bursts_end([1.0, 0.5, 0.001, 0.0]) == 2
