#!/usr/bin/env python3
"""Writes the 2 x 370 tap FIR0 tail of the Leslie cabinets for `NS4_LESLIE_TAIL`.

The coefficients are firmware-derived and never tracked (D20, D128). They are the final DM words
of the boot log of the PNO core 1 (`target/bulk/pno_core1.script`, made by
`tools/arm_bulk_tables.py capture`): the left cabinet run `0x967FE..0x96968` and the right cabinet
run `0x96634..0x9679E`, 370 words each, oldest tap first (lag 401 .. lag 32;
`docs/research/b3-leslie-fir-accel.md` s2). Output: 740 little endian words, left run first.

    python tools/fx_leslie_tail.py target/bulk/pno_core1.script leslie_tail.bin
    $env:NS4_LESLIE_TAIL = "leslie_tail.bin"
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from fx_leslie_ir import boot_state  # noqa: E402

TAPS = 370
LEFT = 0x967FE
RIGHT = 0x96634


def tail_words(boot: dict[int, int]) -> list[int]:
    """The left run then the right run; a word the log never wrote reads 0 (the image holds 0)."""
    return [boot.get(base + k, 0) for base in (LEFT, RIGHT) for k in range(TAPS)]


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("script", type=Path, help="pno_core1.script")
    ap.add_argument("out", type=Path)
    ns = ap.parse_args(argv)
    words = tail_words(boot_state(ns.script))
    ns.out.write_bytes(struct.pack(f"<{len(words)}I", *words))
    nz = sum(1 for w in words if w)
    print(f"{len(words)} words, {nz} non zero -> {ns.out}")
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
