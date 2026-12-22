"""Grid table reader of `arp_grid_tables` on a synthetic image."""

from __future__ import annotations

import struct

import arp_grid_tables as grid


def image() -> bytes:
    """18 pointers to 8-point grids; the upper nine move the second point to 2/3."""
    base = grid.TABLE_OFFSET + 4 * grid.GRIDS
    code = bytearray(base)
    blobs = []
    for swung in (False, True):
        points = [4 * i for i in range(8)]
        if swung:
            points = [8 * (i // 2) + (16 / 3 if i % 2 else 0) for i in range(8)]
        blob = struct.pack("<II", len(points), 0)
        blob += b"".join(struct.pack("<II", round(p * grid.UNIT), 0) for p in points)
        blobs.append((len(code), blob))
        code += blob
    for entry in range(grid.GRIDS):
        at = blobs[entry // grid.DIVISIONS][0]
        struct.pack_into("<I", code, grid.TABLE_OFFSET + 4 * entry, grid.LOAD_ADDRESS + at)
    return bytes(code)


def test_summary_of_straight_and_gate_grids() -> None:
    lines = grid.rows(image())
    assert lines[0] == "0,0,0,8,32,0.5000"
    assert lines[9] == "9,0,1,8,32,0.6667"
    assert len(lines) == grid.GRIDS
