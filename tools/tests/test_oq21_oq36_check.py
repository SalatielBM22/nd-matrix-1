"""Unit tests for tools/oq21_oq36_check.py using synthetic in-memory fixtures."""

from __future__ import annotations

import struct
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import oq21_oq36_check as chk


def _make_synthetic_biquad_image(offset: int = chk.BIQUAD_ROW_BYTES) -> bytes:
    buf = bytearray(offset + chk.BIQUAD_SIZE_BYTES + chk.BIQUAD_ROW_BYTES)
    # Previous row: distinct negative values
    struct.pack_into(f"<{chk.BIQUAD_COLS}f", buf, offset - chk.BIQUAD_ROW_BYTES, *[-2.0] * 128)
    # 3 groups x 6 rows x 128 cols: group 0 = 1.0, group 1 = 2.0, group 2 = 0.5
    scales = (1.0, 2.0, 0.5)
    for g, scale in enumerate(scales):
        for r in range(chk.BIQUAD_ROWS_PER_GROUP):
            row_off = offset + (g * chk.BIQUAD_ROWS_PER_GROUP + r) * chk.BIQUAD_ROW_BYTES
            struct.pack_into(f"<{chk.BIQUAD_COLS}f", buf, row_off, *[scale] * 128)
    # Next row: Q-like ramp 0.1 .. 10.0
    next_vals = [0.1 + 9.9 * i / 127.0 for i in range(chk.BIQUAD_COLS)]
    struct.pack_into(f"<{chk.BIQUAD_COLS}f", buf, offset + chk.BIQUAD_SIZE_BYTES, *next_vals)
    return bytes(buf)


def test_check_biquad_table_dimensions_and_ratios() -> None:
    offset = chk.BIQUAD_ROW_BYTES
    code = _make_synthetic_biquad_image(offset)
    res = chk.check_biquad_table(code, offset=offset)
    assert res["size_bytes"] == 9216
    assert res["end"] == offset + 9216
    assert res["all_finite"] is True
    assert res["row_prev_minmax"] == (-2.0, -2.0)
    lo, hi = res["row_next_minmax"]  # type: ignore[misc]
    assert lo == pytest.approx(0.1)
    assert hi == pytest.approx(10.0)
    ratios = res["ratios"]  # type: ignore[assignment]
    assert ratios[0]["A"] == pytest.approx((2.0, 0.5))
    assert ratios[127]["C'"] == pytest.approx((2.0, 0.5))


def test_check_biquad_table_short_buffer_raises() -> None:
    with pytest.raises(ValueError, match="too short"):
        chk.check_biquad_table(b"\x00" * 100, offset=0)


def test_check_stage_gain_table_matches_db_formula() -> None:
    vals = [10.0 ** ((i - 12) / 20.0) for i in range(chk.STAGE_GAIN_LEN)]
    code = b"\x00" * 16 + struct.pack(f"<{chk.STAGE_GAIN_LEN}f", *vals)
    res = chk.check_stage_gain_table(code, offset=16)
    assert res["size_bytes"] == 76
    assert res["i0"] == pytest.approx(10.0 ** (-12 / 20.0))
    assert res["i12"] == pytest.approx(1.0)
    assert res["i18"] == pytest.approx(10.0 ** (6 / 20.0))
    assert float(res["max_abs_err"]) < 1e-6  # type: ignore[arg-type]


def test_check_stage_gain_table_short_buffer_raises() -> None:
    with pytest.raises(ValueError, match="too short"):
        chk.check_stage_gain_table(b"\x00" * 40, offset=0)


def test_find_literal_refs_and_exact_table_match() -> None:
    target = 0xC02F730C
    old = b"\x00" * 8 + struct.pack("<I", target) + b"\x11\x22\x33\x44"
    new = b"\xaa" * 12 + old
    assert chk.find_literal_refs(old, target) == [chk.LOAD_BASE + 8]
    assert chk.find_literal_refs(old, 0xDEADBEEF) == []
    assert chk.find_exact_table_match(new, old, 12, 4) == (24, 12)
    assert chk.find_exact_table_match(b"\x00" * 8, old, 12, 4) is None


def test_scan_pno_descriptors_finds_matching_words() -> None:
    buf = struct.pack("<IIII", 0, 0xB0164, 0, 0xB03F9)
    hits = chk.scan_pno_descriptors(buf, (0xB03F9, 0xB0164, 0xC0230))
    assert hits == [(0xB03F9, 12), (0xB0164, 4)]


def test_scan_pno_descriptors_ignores_unaligned_matches() -> None:
    # Unaligned 0xB0164 at offset 1, followed by an aligned 0xB0164 at offset 8.
    buf = b"\x00" + struct.pack("<I", 0xB0164) + b"\x00\x00\x00" + struct.pack("<I", 0xB0164)
    hits = chk.scan_pno_descriptors(buf, (0xB0164,))
    assert hits == [(0xB0164, 8)]
