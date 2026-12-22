#!/usr/bin/env python3
"""Where the tables the ARM builds from the bank at `0x2f730c` are sent.

`0xC01BE108` interpolates the rows of the `3 x 6 x 128` float bank at `bank0_CODE` offset
`0x2f730c`, packs two 129 word tables and writes each to three DSP cores. The destinations come
from two record arrays that the static initialisers build in RAM, so this boots the image in the
ARM harness and prints them: object index, target, DSP chip and core, DM word.

    uv run --with unicorn --with capstone python tools/arm_biquad_bank_dest.py \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin

Note: `docs/research/fx-eq-words.md` s5. Addresses and counts only (D20, D128).
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

#: VERIFIED (OS v1.66): literal pool words of `0xC01BE108` (`0xC01BE948`, `0xC01BEA68`); the code
#: indexes `obj[0]` (0..5) x 3 records of 16 bytes `{target, address, size, tag}`.
TABLES = (0xC054A468, 0xC054A588)
OBJECTS, CORES_PER_OBJECT, RECORD_BYTES = 6, 3, 16
#: VERIFIED (run): `0xC027A8E8`, target index to comm index.
COMM_OF_TARGET = (0, 0, 1, 1, 2, 2, 3, 4)
#: EMPIRICAL: comm index to chip in image order (`docs/research/arm-param-messages.md` s3).
CHIPS = ("FX", "PNO", "ORG", "SY", "SMP")
#: VERIFIED: `docs/research/arm-organ-messages.md` (system address of DM word `w` of core 1 and 2).
CORE_BASES = {1: 0x28000000, 2: 0x28800000}
CORE_SPAN = 0x400000


class Destination(NamedTuple):
    table: int
    obj: int
    target: int
    chip: str
    core: int
    dm: int


def dm_word(address: int) -> tuple[int, int]:
    """`(core, DM word)` of a system byte address in a core's L1 window."""
    for core, base in CORE_BASES.items():
        if base <= address < base + CORE_SPAN:
            return core, (address - base) // 4
    raise ValueError(f"{address:#x} is in no core window")


def destinations(read32: Callable[[int], int]) -> list[Destination]:
    out = []
    for table, base in enumerate(TABLES):
        for obj in range(OBJECTS):
            for j in range(CORES_PER_OBJECT):
                at = base + (obj * CORES_PER_OBJECT + j) * RECORD_BYTES
                target, address = read32(at), read32(at + 4)
                core, dm = dm_word(address)
                chip = CHIPS[COMM_OF_TARGET[target]]
                out.append(Destination(table, obj, target, chip, core, dm))
    return out


def main(argv: list[str]) -> int:  # pragma: no cover - needs unicorn and the firmware
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    a = ap.parse_args(argv)
    import arm_boot_full as boot

    emu = boot.prepare(a.code, a.sram)
    for d in destinations(emu.read32):
        print(f"table {d.table} object {d.obj} target {d.target} {d.chip} core {d.core} {d.dm:#x}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
