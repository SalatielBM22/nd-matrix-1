"""Unit tests for cross-platform ND Matrix 1 icon generation (`tools/release_icons.py`)."""

from __future__ import annotations

import struct

import release_icons


def test_svg_contains_m1_and_gradient() -> None:
    assert "M1" in release_icons.APP_SVG_ICON
    assert "#38bdf8" in release_icons.APP_SVG_ICON
    assert "#090b10" in release_icons.APP_SVG_ICON


def test_png_ico_and_icns_headers_are_valid() -> None:
    png = release_icons.build_png_bytes(32)
    assert png.startswith(b"\x89PNG\r\n\x1a\n")

    ico = release_icons.build_ico_bytes((32, 64))
    reserved, kind, count = struct.unpack("<HHH", ico[:6])
    assert (reserved, kind, count) == (0, 1, 2)

    icns = release_icons.build_icns_bytes()
    assert icns[:4] == b"icns"
    (total_len,) = struct.unpack(">I", icns[4:8])
    assert total_len == len(icns)
    assert b"ic07" in icns and b"ic08" in icns
