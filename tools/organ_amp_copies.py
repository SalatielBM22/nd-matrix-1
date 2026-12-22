#!/usr/bin/env python3
"""Which Amp routines of the FX image does the organ (PNO core 1) hold a byte copy of?

The organ FX units run on the PNO DSP chip. This compares the raw parcels of the ported FX
routines with the PNO core 1 image, so a port verified on the FX image covers the organ too.
Research note: `docs/research/organ-amp-copies.md`.

    python tools/organ_amp_copies.py target/fw_unpacked/bank0_CODE.bin

Prints addresses and verdicts only; no firmware bytes (D20, D128).
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

import ns4_dsp_images
import ns4_dsp_ldr

# VERIFIED (run of this tool, OS v1.66): name -> (FX core 1, FX core 2 and PNO core 1 starts,
# length), short-word pcs; the FX pcs are runs 12 and 15 of `fx-chain-install.md`.
ROUTINES = {
    "tone stack, 2 frames": (0x124D68, 0x1243F4, 0x1250CF, 0xA3),
    "tone stack, 4 frames": (0x124E0B, 0x124497, 0x125172, 0xEF),
    "LP24 / HP24 pair": (0x124EFA, 0x124586, 0x125261, 0x110),
}


def code(sram: bytes, start: int, length: int) -> list[int]:
    """`length` parcels from short word `start` of a flat SRAM image (byte = 2 pc)."""
    return [p for (p,) in struct.iter_unpack("<H", bytes(sram[2 * start : 2 * (start + length)]))]


def differences(fx: list[int], pno: list[int], shift: int) -> tuple[int, int]:
    """`(relocated, other)` differing parcels. Relocated: an address moved by the routine's own
    `shift` (PNO start minus FX start, low 16 bits)."""
    moved = [(b - a) & 0xFFFF for a, b in zip(fx, pno, strict=True) if a != b]
    relocated = sum(d == shift & 0xFFFF for d in moved)
    return relocated, len(moved) - relocated


def compare(fx1: bytes, fx2: bytes, pno1: bytes) -> list[tuple[str, int, list[tuple[int, int]]]]:
    """`(name, PNO pc, [(relocated, other) against FX core 1, then core 2])` per routine."""
    out = []
    for name, (s1, s2, pno, length) in ROUTINES.items():
        copy = code(pno1, pno, length)
        if not any(copy) or len(copy) != length:
            out.append((name, pno, [(0, length), (0, length)]))
            continue
        both = [differences(code(f, s, length), copy, pno - s) for f, s in ((fx1, s1), (fx2, s2))]
        out.append((name, pno, both))
    return out


def core_srams(image: bytes) -> list[bytearray]:
    """Flat SRAM images of the two cores of one DSP loader stream."""
    blocks, _ = ns4_dsp_ldr.parse_blocks(image)
    return [ns4_dsp_ldr.sram_image(image, core) for core in ns4_dsp_ldr.split_cores(blocks)]


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("code", type=Path, help="unpacked bank0_CODE.bin")
    args = p.parse_args(argv)
    data = args.code.read_bytes()
    chain = ns4_dsp_images.find_chain(data)
    images = [data[off : off + length] for off, length in chain[:2]]  # FX, PNO
    (fx1, fx2), (pno1, _) = (core_srams(i) for i in images)
    rows = compare(fx1, fx2, pno1)
    for name, pc, ((r1, o1), (r2, o2)) in rows:
        print(
            f"{name}: PNO core 1 {pc:#x} vs FX core 1: {o1} other, {r1} relocated; "
            f"vs FX core 2: {o2} other, {r2} relocated"
        )
    return 0 if all(o == 0 for _, _, both in rows for _, o in both) else 1


if __name__ == "__main__":
    sys.exit(main())
