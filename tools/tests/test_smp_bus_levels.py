import math
import struct

import smp_bus_levels as b

R = b.FRAME_RATE


def pack(x: list[float]) -> bytes:
    return b"".join(struct.pack("<ff", v, v) for v in x)


def tone(n: int, amp: float, start: int = 0, total: int | None = None) -> list[float]:
    total = total or n + start
    return [
        amp * math.sin(2 * math.pi * 261.6 * (i - start) / R) if start <= i < start + n else 0.0
        for i in range(total)
    ]


def test_mono_mixes_and_drops_nonfinite():
    d = struct.pack("<ffff", 1.0, 0.0, float("nan"), 0.5)
    assert b.mono(d) == [0.5, 0.25]
    assert b.mono(b"") == []


def test_silent_file_has_no_onset():
    lv = b.bus_levels(pack([0.0] * 5000))
    assert lv["onset_s"] is None and lv["held_rms_db"] is None and lv["peak_db"] is None


def test_held_window_of_a_tone_with_a_delay():
    start = int(0.05 * R)
    lv = b.bus_levels(pack(tone(int(0.5 * R), 0.1, start)))
    assert abs(lv["onset_s"] - 0.05) < 0.004
    assert abs(lv["held_peak_db"] - b.db(0.1)) < 0.2
    assert abs(lv["held_rms_db"] - (b.db(0.1) - 3.01)) < 0.3


def test_short_file_has_no_held_window():
    lv = b.bus_levels(pack(tone(int(0.05 * R), 0.1)))
    assert lv["onset_s"] is not None and lv["held_rms_db"] is None


def test_layer_bus_addresses():
    assert b.LAYER_BUS == {"A": 0x9404E, "B": 0x9405A}


def test_a_capture_that_ends_inside_the_window_has_no_held_level():
    lv = b.bus_levels(pack(tone(int(0.15 * R), 0.1)))  # 0.15 s: window ends at 0.2375 s
    assert lv["onset_s"] is not None and lv["held_rms_db"] is None and lv["held_peak_db"] is None
    full = b.bus_levels(pack(tone(int(0.3 * R), 0.1)))
    assert full["held_rms_db"] is not None
