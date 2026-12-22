#!/usr/bin/env python3
"""Do the FX and PNO copies of the two cabinet routines carry the same code?

Routine B (FX core 2 `0x122B1D`) is the Leslie cabinet row routine `0x1237F8` of the PNO chip,
which is already ported (`fx/fw_leslie_callee.rs`). This compares the flat SRAM images of
`tools/ns4_dsp_ldr.py --sram`, short word by short word, and prints counts only (D20, D128).

    python -I tools/fx_cabinet_copies.py FX/core2_sram.bin FX/core1_sram.bin PNO/core1_sram.bin
"""

from __future__ import annotations

import sys
from pathlib import Path

#: name -> (length in short words, entry in FX core 2, FX core 1, PNO core 1)
ROUTINES = {
    "cabinet A": (0x100, 0x122A1D, 0x123391, 0x1236F8),
    "cabinet B": (0x11C, 0x122B1D, 0x123491, 0x1237F8),
}


def differing(a: bytes, a_pc: int, b: bytes, b_pc: int, length: int) -> int:
    """Number of short words that differ between two routines of flat SRAM images."""
    x, y = a[a_pc * 2 : (a_pc + length) * 2], b[b_pc * 2 : (b_pc + length) * 2]
    if len(x) != length * 2 or len(y) != length * 2:
        raise ValueError("image too short for the routine")
    return sum(x[i : i + 2] != y[i : i + 2] for i in range(0, len(x), 2))


def main(argv: list[str]) -> int:
    fx2, fx1, pno1 = (Path(p).read_bytes() for p in argv)
    for name, (length, pc2, pc1, pc_pno) in ROUTINES.items():
        d1 = differing(fx2, pc2, fx1, pc1, length)
        d2 = differing(fx2, pc2, pno1, pc_pno, length)
        print(f"{name}: {length} short words, differing from FX core 2: FX1 {d1}, PNO1 {d2}")
    return 0


if __name__ == "__main__":  # pragma: no cover - thin CLI
    sys.exit(main(sys.argv[1:]))
