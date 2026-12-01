#!/usr/bin/env python3
"""Write the ARM EEPROM image that boots the firmware with a given `.ns4p` stored as its program.

The golden harness (`crates/nord-lle/src/golden/`) takes a scenario's program from
`DIR/arm/<file>` (`scenario::SAMPLE_EEPROM` = `eeprom-sample.bin`): the ARM decides which chip a
key sounds on, so a scenario cannot force one, but it can boot with a program that addresses it.
The record patching is `arm_program_load.build_image` (OQ25, `engine-routing.md` s7); nothing
here boots the firmware, so it needs neither unicorn nor the unpacked images.

    python tools/make_program_eeprom.py target/oled/eeprom.bin \
        "factory_programs/Program/Bank A/Acoustic Guitar.ns4p" "$NS4_LLE_DIR/arm/eeprom-sample.bin"

The result is derived data under a git-ignored directory, never committed (D20, D128).
"""

from __future__ import annotations

import argparse
from pathlib import Path

import arm_program_load as apl

NAME_MAX = 23  # the stored record name field (`apl.patch_stream` refuses a longer one)


def make_image(eeprom: bytes, program: bytes, name: str) -> bytes:
    """`eeprom` with `program` stored as its record; the name is cut to the record's field."""
    return apl.build_image(eeprom, program, name[:NAME_MAX])


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("eeprom", type=Path, help="base image (`arm_store.py store` output)")
    ap.add_argument("program", type=Path, help="the `.ns4p` to store")
    ap.add_argument("out", type=Path)
    ns = ap.parse_args(argv)
    image = make_image(ns.eeprom.read_bytes(), ns.program.read_bytes(), ns.program.stem)
    ns.out.parent.mkdir(parents=True, exist_ok=True)
    ns.out.write_bytes(image)
    print(f"{ns.out}: {len(image)} bytes, program {ns.program.stem[:NAME_MAX]!r}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
