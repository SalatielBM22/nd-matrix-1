#!/usr/bin/env python3
"""The ARM's rotor stop positions: menu names and the angle sent for each (v1.66).

The popup code (`0xC013D028`, `0xC013D16C`) takes the preset value `p` (1..6), reads the pair
`(horn, rotor)` at `0xC02C01EC + 8 (p - 1)` and hands it to `0xC02098A4`, which sends each value
to the DSP as `value << 25`: 128 units are one turn of the `u32` rotor phase. The names are the
pointer table at `0xC02C01C4`. Prints derived numbers only (D20, D128).

    python -I tools/arm_rotor_stop.py target/fw_unpacked/bank0_CODE.bin
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

BASE = 0xC0000000
NAME_TABLE = 0xC02C01C4
ANGLE_TABLE = 0xC02C01EC
POSITIONS = 6
UNITS_PER_TURN = 128


def names(image: bytes, base: int = BASE, table: int = NAME_TABLE) -> list[str]:
    """Menu names of preset values 1..6."""
    out = []
    for i in range(POSITIONS):
        ptr = struct.unpack_from("<I", image, table - base + 4 * i)[0] - base
        out.append(image[ptr : image.index(b"\0", ptr)].decode("ascii"))
    return out


def angles(image: bytes, base: int = BASE, table: int = ANGLE_TABLE) -> list[tuple[int, int]]:
    """`(horn, rotor)` units of preset values 1..6."""
    return [struct.unpack_from("<2I", image, table - base + 8 * i) for i in range(POSITIONS)]


def offset_degrees(units: int, front: int) -> float:
    """Signed angle of `units` from the Front Center value, in (-180, 180]."""
    d = (units - front) % UNITS_PER_TURN
    if d > UNITS_PER_TURN // 2:
        d -= UNITS_PER_TURN
    return d * 360.0 / UNITS_PER_TURN


def main(argv: list[str]) -> int:
    image = Path(argv[0]).read_bytes()
    table = angles(image)
    for name, (horn, rotor) in zip(names(image), table, strict=True):
        print(f"{name}: horn {horn} rotor {rotor} = {offset_degrees(horn, table[0][0]):+.1f} deg")
    return 0


if __name__ == "__main__":  # pragma: no cover - thin CLI
    sys.exit(main(sys.argv[1:]))
