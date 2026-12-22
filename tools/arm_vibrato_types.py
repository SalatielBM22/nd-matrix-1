#!/usr/bin/env python3
"""Which program bits hold the B3, Vox and Farfisa vibrato types, by firmware recall.

Patches the three fields of one `.ns4p` to the values given, puts it into the Store record of the
EEPROM image (`arm_program_load.build_image`), boots the full machine so the firmware recalls it,
and reads edits `0x168`, `0x169`, `0x16A` of the organ layer stores. Exit code 0 when the
firmware holds exactly the patched values.

    C=target/fw_unpacked
    python tools/arm_vibrato_types.py $C/bank0_CODE.bin $C/bank0_SRAM.bin \\
        --eeprom target/oled/eeprom.bin program.ns4p --types 4,0,3

`--eeprom` is the image of `arm_store.py store`. Needs `unicorn` and the unpacked firmware.
Result: `docs/research/organ-vibrato-types.md`.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

# file offset of the organ block: 48 byte CBIN header, then payload offset 45
ORGAN_OFFSET = 48 + 45
# (first bit inside the organ block, width) of the B3, Vox and Farfisa types
FIELDS = ((130, 3), (133, 2), (135, 2))
EDIT_IDS = (0x168, 0x169, 0x16A)


def patch_types(program: bytes, values: tuple[int, int, int]) -> bytes:
    """`program` with the three vibrato type fields set to `values` (B3, Vox, Farfisa)."""
    out = bytearray(program)
    for (first, width), value in zip(FIELDS, values, strict=True):
        if not 0 <= value < 1 << width:
            raise ValueError(f"value {value} does not fit {width} bits")
        for i in range(width):
            bit = first + i
            byte, mask = ORGAN_OFFSET + bit // 8, 0x80 >> (bit % 8)
            out[byte] = (out[byte] & ~mask) | (mask if value >> (width - 1 - i) & 1 else 0)
    return bytes(out)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the local firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("program", type=Path)
    ap.add_argument("--eeprom", type=Path, required=True)
    ap.add_argument("--types", required=True, help="B3,Vox,Farfisa")
    ap.add_argument("--ticks", type=int, default=300)
    ns = ap.parse_args(argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import arm_edit_capture as aec
    import arm_program_load as pg
    import arm_screens as sc

    values = tuple(int(v) for v in ns.types.split(","))
    program = patch_types(ns.program.read_bytes(), values)
    session = sc.Session(ns.image, ns.sram)
    session.load_eeproms(pg.build_image(ns.eeprom.read_bytes(), program, "Probe"))
    session.boot()
    session.run(ns.ticks)
    emu = session.emu
    held: dict[int, set[int]] = {edit: set() for edit in EDIT_IDS}
    for store in (s for s in aec.find_stores(emu) if s.kind == "organ"):
        for edit in EDIT_IDS:
            cell = aec.value_cell(emu, store.address, edit)
            if cell:
                held[edit].add(emu.read32(cell))
    print(f"patched {values} held {[sorted(held[e]) for e in EDIT_IDS]}")
    return int([held[e] for e in EDIT_IDS] != [{v} for v in values])


if __name__ == "__main__":
    sys.exit(main())
