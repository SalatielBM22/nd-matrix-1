#!/usr/bin/env python3
"""Static decode of the Vox tone / wave word (drawbar 9) of the host firmware.

The level setter `0xC0228E00(this, id, value)` handles id 8 (Db9) in `0xC0228E4C`: it indexes a
nine entry table at `0xC0228E58` with the stored drawbar value `v` (0..8). Every case loads three
constants (`ldr` or `mov`), stores two of them to `[this + 0xDE4]` (float) and `[this + 0xDE8]`
(float) and then sends two DSP words through the sender `0xC001FF18(word, int)`:

    DM(table_A[rec]) = r1 as 23-bit fixed point   (A = 0xC0443D90 -> 0x95FC6 for record 0)
    DM(table_B[rec]) = [this + 0xDE8] as float    (B = 0xC0443DD8 -> 0x95FC7 for record 0)

Those two words are the gain targets `G + 0`, `G + 1` of the Vox output stage `0x1229B3`
(`y = (out_3 g1 + out_1 g2) * 0.090075 * gain`), so the tone word crossfades the three-section
filtered path and the DC-blocked path. Usage:

    python tools/arm_vox_tone.py C:/tmp/lledir5/arm/bank0_CODE.bin

Result: docs/research/organ-vox-tone.md. Needs `capstone` only for the CLI listing.
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

import arm_layout as al

LOAD_BASE = 0xC0000000
TONE_TABLE = 0xC0228E58  # 9 case addresses, indexed by the stored drawbar value
CASES = 9
FIXED_ONE = float(1 << 23)


def word(code: bytes, addr: int) -> int:
    return struct.unpack_from("<I", code, addr - LOAD_BASE)[0]


def as_float(bits: int) -> float:
    return struct.unpack("<f", struct.pack("<I", bits))[0]


def decode_case(code: bytes, addr: int) -> dict[str, int]:
    """Registers `r1`, `r2`, `r3` after the first three instructions of a tone case.

    Handles `ldr rX, [pc, #imm]` (literal pool) and `mov rX, #imm` (rotated immediate), the
    only two forms the nine cases use.
    """
    regs: dict[str, int] = {}
    for k in range(3):
        a = addr + 4 * k
        ins = word(code, a)
        rd = (ins >> 12) & 0xF
        if ins & 0x0FFF0000 == 0x059F0000:  # ldr rd, [pc, #imm12]
            regs[f"r{rd}"] = word(code, a + 8 + (ins & 0xFFF))
        elif ins & 0x0FFF0000 == 0x03A00000:  # mov rd, #imm8 ror 2 rot
            rot = 2 * ((ins >> 8) & 0xF)
            imm = ins & 0xFF
            regs[f"r{rd}"] = ((imm >> rot) | (imm << (32 - rot))) & 0xFFFFFFFF if rot else imm
        else:
            raise ValueError(f"unexpected instruction {ins:#010x} at {a:#x}")
    return regs


def tone_targets(code: bytes) -> list[tuple[float, float]]:
    """Gain targets `(G + 0, G + 1)` the ARM sends for drawbar-9 values 0..8.

    `G + 0` is `r1 / 2^23` (the int the sender turns into a float), `G + 1` the float stored at
    `[this + 0xDE8]` (`r3`).
    """
    out = []
    for v in range(CASES):
        regs = decode_case(code, word(code, TONE_TABLE + 4 * v))
        out.append((regs["r1"] / FIXED_ONE, as_float(regs["r3"])))
    return out


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("code")
    ns = ap.parse_args(argv)
    code = Path(ns.code).read_bytes()
    al.bind(code)  # v1.68: translate the module level v1.66 addresses (arm_layout)
    for v, (g1, g2) in enumerate(tone_targets(code)):
        print(f"value {v}: G+0 = {g1:.7f}  G+1 = {g2:.7f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
