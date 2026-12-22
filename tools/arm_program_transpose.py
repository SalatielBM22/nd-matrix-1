#!/usr/bin/env python3
"""Recall a patched `.ns4p` in the ARM firmware and read back Program Transpose (OQ64).

The program's Global block gets bit 30 (`--enable`) and bits 31..34 (`--raw`) replaced, is stored
as the EEPROM Store record (`arm_program_load.py`), recalled by a full boot, and the value cells of
`Edt_Com_kTransposeEnable` (`0xd8`) and `Edt_Com_kTransposeValue` (`0xd9`) are printed.

    python tools/arm_program_transpose.py target/fw_unpacked/bank0_CODE.bin \
        target/fw_unpacked/bank0_SRAM.bin --eeprom target/oled/eeprom.bin \
        program.ns4p --enable 0 --raw 10

A boot takes a few minutes. Needs `unicorn` and the unpacked firmware.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

# The `.ns4p` payload starts after the 48-byte CBIN header.
HEADER = 48
ENABLE_BIT, VALUE_BIT, VALUE_BITS = 30, 31, 4
EDIT_IDS = {"enable": 0xD8, "value": 0xD9}


def put_bits(data: bytearray, position: int, width: int, value: int) -> None:
    """Writes `value` MSB first at payload bit `position`."""
    for k in range(width):
        byte, bit = HEADER + (position + k) // 8, 7 - (position + k) % 8
        data[byte] = data[byte] & ~(1 << bit) | (((value >> (width - 1 - k)) & 1) << bit)


def patch(program: bytes, enable: int, raw: int) -> bytes:
    """`program` with the Transpose enable bit and raw 4-bit value replaced."""
    out = bytearray(program)
    put_bits(out, ENABLE_BIT, 1, enable)
    put_bits(out, VALUE_BIT, VALUE_BITS, raw)
    return bytes(out)


def signed(word: int) -> int:
    """A 32-bit cell word as a signed integer."""
    return word - (1 << 32) if word >= 1 << 31 else word


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the local firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--eeprom", type=Path, required=True)
    ap.add_argument("program", type=Path)
    ap.add_argument("--enable", type=int, choices=(0, 1), required=True)
    ap.add_argument("--raw", type=int, choices=range(16), required=True)
    ap.add_argument("--ticks", type=int, default=300)
    ns = ap.parse_args(argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import arm_edit_capture as cap
    import arm_program_load as pl
    import arm_screens as sc

    program = patch(ns.program.read_bytes(), ns.enable, ns.raw)
    session = sc.Session(ns.image, ns.sram)
    session.load_eeproms(pl.build_image(ns.eeprom.read_bytes(), program, "Probe"))
    session.boot()
    session.run(ns.ticks)
    emu = session.emu
    for name, edit_id in EDIT_IDS.items():
        values = set()
        for store in cap.find_stores(emu):
            cell = cap.value_cell(emu, store.address, edit_id)
            if cell is not None:
                values.add(signed(emu.read32(cell)))
        print(f"{name}: {sorted(values)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
