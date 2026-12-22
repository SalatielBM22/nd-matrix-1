import sty_env_table as t


def test_curve_clamps_or_extrapolates_outside_the_anchor_keys():
    values = (-44, 0, 36)
    assert [t.anchored(values, k, extrapolate=False) for k in (0, 40, 64, 88, 128)] == [
        -44,
        -44,
        0,
        36,
        36,
    ]
    # Extrapolated and floored: the firmware's words at keys 0 and 127 of this triple.
    assert t.anchored(values, 0, extrapolate=True) == -118
    assert t.anchored(values, 127, extrapolate=True) == 94


def test_predict_matches_captured_words():
    # Carina Accordion 1: release bytes 23, 12, 23, a flat floor of 64 (top byte 0), attack gate off.
    assert t.predict(64, (23, 12, 23), (0, 0, 0), (64, 64, 64), False) == 0x00C0F500
    assert t.predict(48, (10, 70, 110), (20, 70, 110), (20, 64, 100), False) == 0xE2C0B000
    assert t.predict(48, (64, 64, 64), (20, 70, 110), (64, 64, 64), True) == 0x00E40000


def test_predict_saturates_the_offset_from_the_middle_key():
    # Captured: bytes 108, 7, 56 give 70 (= -57 + 127) at key 0, bytes 0, 127, 0 give -65.
    assert t.predict(0, (64, 64, 64), (0, 0, 0), (108, 7, 56), False) >> 24 == 70
    assert t.predict(0, (64, 64, 64), (0, 0, 0), (0, 127, 0), False) >> 24 == 256 - 65


def test_off_by_is_the_largest_byte_lane_difference():
    assert t.off_by(0x3AE10000, 0x3BE10000) == 1
    assert t.off_by(0x00C0F500, 0x00C0F500) == 0
