import struct

import sty_apply_map as am


def f32(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def test_sty_byte_matches_the_parser_layout():
    assert [am.sty_byte(o) for o in (0x54, 0x5C, 0x100, 0x128, 0x148, 0x154)] == [
        0,
        1,
        42,
        79,
        87,
        90,
    ]
    # struct 0x104..0x124 is field by group: word 0 of groups 0..2, then words 1 and 2.
    assert [am.sty_byte(o) for o in (0x104, 0x108, 0x10C, 0x110, 0x11C)] == [43, 55, 67, 47, 51]
    assert am.sty_byte(0x58) is None


def test_fit_law_names_each_conversion():
    assert am.fit_law([(n, ((n - 64) << 24) & 0xFFFFFFFF) for n in (1, 64, 127)]) == "(n-64)<<24"
    assert am.fit_law([(n, f32(n / 127)) for n in (1, 64, 127)]) == "float n/127"
    assert am.fit_law([(n, f32(n / 10)) for n in (10, 2000)]) == "float n/10"
    assert am.fit_law([(n, f32(n)) for n in (10, 2000)]) == "float n"
    assert am.fit_law([(1, 7), (2, 9)]) == ""


def test_fitted_rows_keep_only_varying_destinations():
    writes = {0x70: {1: {0x10: 1, 0x20: 5}, 2: {0x10: 2, 0x20: 5}}}
    assert am.fitted_rows(writes) == [
        "0x70,6,1,0x10,0x00000001,n",
        "0x70,6,2,0x10,0x00000002,n",
    ]
