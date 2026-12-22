#!/usr/bin/env python3
"""Fine Tune menu value to tune-table index, checked against the ARM code (v1.66).

`Edt_Sys_kFineTune` (edit 0x35, -50..50, `docs/research/data/arm-edit-params.csv`) reaches the
table `0xC027D9D8` as `trunc(value * 64 / 50) + base + 0x1F3`; the table steps by 1/128 semitone.

Usage: python tools/arm_fine_tune.py <bank0_CODE.bin>   (local file, never committed)
"""

from __future__ import annotations

import math
import struct
import sys

BASE_ADDR = 0xC0000000
# The handler of edit 0x35; its first instructions scale the value:
# smull by 0x51EB851F then `asr #4` (a divide by 50; the divide by 100 would be `asr #5`).
HANDLER = 0xC022A8AC
TABLE = 0xC027D9D8
INDEX_ZERO = 0x1F3
CENTS_PER_ENTRY = 100.0 / 128.0


def table_offset(value: int) -> int:
    """Entries from the default for menu value `value` (C division, toward zero)."""
    q = abs(value * 64) // 50
    return q if value >= 0 else -q


def handler_offset(code: bytes, value: int) -> int:
    """Run the handler `0xC022A8AC` up to its store and return the scaled value it computed."""
    from unicorn import UC_ARCH_ARM, UC_MODE_ARM, Uc
    from unicorn.arm_const import UC_ARM_REG_R1, UC_ARM_REG_SP

    uc = Uc(UC_ARCH_ARM, UC_MODE_ARM)
    size = (len(code) + 0xFFF) & ~0xFFF
    uc.mem_map(BASE_ADDR, size)
    uc.mem_write(BASE_ADDR, code)
    stack = 0x10000000
    uc.mem_map(stack, 0x1000)  # the handler pushes lr first
    uc.reg_write(UC_ARM_REG_SP, stack + 0x800)
    # `this` is null here and the handler also reads two BSS words: map zero pages for both
    uc.mem_map(0, 0x1000)
    uc.mem_map(0xC05A0000, 0x1000)
    uc.reg_write(UC_ARM_REG_R1, value & 0xFFFFFFFF)
    # stop before `str r1, [ip]` (0xc022a8d0): r1 then holds the quotient
    uc.emu_start(HANDLER, HANDLER + 0x24)
    r1 = uc.reg_read(UC_ARM_REG_R1)
    return r1 - (1 << 32) if r1 & 0x80000000 else r1


def table_cents(code: bytes, value: int) -> float:
    """Cents the table applies for `value`, relative to the default entry."""

    def word(i: int) -> int:
        return struct.unpack_from("<I", code, TABLE - BASE_ADDR + 4 * i)[0]

    return 1200.0 * math.log2(word(INDEX_ZERO + table_offset(value)) / word(INDEX_ZERO))


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__)
        return 2
    with open(argv[1], "rb") as f:
        code = f.read()
    bad = [v for v in range(-50, 51) if handler_offset(code, v) != table_offset(v)]
    worst = max(abs(table_cents(code, v) - v) for v in range(-50, 51))
    print(f"values -50..50: {len(bad)} index mismatches; max |table - value| = {worst:.3f} cent")
    for v in (-50, -1, 1, 3, 50):
        print(f"  value {v:+d}: offset {table_offset(v):+d}, {table_cents(code, v):+.3f} cent")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
