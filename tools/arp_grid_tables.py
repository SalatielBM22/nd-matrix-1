#!/usr/bin/env python3
"""Arpeggiator Master Clock grids of the ARM image (numbers only).

The Glue update picks the grid of a Master Clock layer from a table of 18 pointers: entries
0..8 are the nine rate divisions (straight grids), entries 9..17 the same nine with the second
point of every pair moved to 2/3 (the boot gate flag, `docs/research/arp-gate-flag-trace.md`).
Every grid covers 32 units. A step is two points, so the grid with `N` points has a step of
`8 / N` beats, anchored at entry 6 = 1/16 (manual and video, `arp-fw-vs-native.md`).

    python tools/arp_grid_tables.py target/fw_unpacked/bank0_CODE.bin \
        --csv docs/research/data/arp-grid-tables.csv
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

# VERIFIED (v1.66 `bank0_CODE`, load address 0xC0000000): 18 grid pointers; entry 6 is the grid
# `0xC02BDF60` that the ARM uses for rate raw 90 / 96 (`arp-fw-vs-native.md` s2).
LOAD_ADDRESS = 0xC0000000
TABLE_OFFSET = 0x2BC3A8
GRIDS = 18
DIVISIONS = 9
UNIT = 65_536.0
CSV_HEADER = "entry,division,gate_grid,points,span_units,second_point_fraction"


def read_grid(code: bytes, entry: int) -> list[float]:
    """Point positions in units of the grid behind table `entry`."""
    pointer = struct.unpack_from("<I", code, TABLE_OFFSET + 4 * entry)[0]
    at = pointer - LOAD_ADDRESS
    count = struct.unpack_from("<I", code, at)[0]
    return [struct.unpack_from("<I", code, at + 8 + 8 * i)[0] / UNIT for i in range(count)]


def summary(points: list[float]) -> tuple[int, int, float]:
    """`(points, span in units, position of the second point inside the first pair)`."""
    count = len(points)
    pair = points[2] - points[0]
    return count, round(pair * count / 2), (points[1] - points[0]) / pair


def rows(code: bytes) -> list[str]:
    out = []
    for entry in range(GRIDS):
        count, span, fraction = summary(read_grid(code, entry))
        out.append(
            f"{entry},{entry % DIVISIONS},{int(entry >= DIVISIONS)},{count},{span},{fraction:.4f}"
        )
    return out


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs local firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("--csv", type=Path, required=True)
    ns = ap.parse_args(argv)
    lines = [CSV_HEADER, *rows(ns.image.read_bytes())]
    ns.csv.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
