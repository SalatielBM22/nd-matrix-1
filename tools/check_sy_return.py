#!/usr/bin/env python3
"""Check the SY voice constants of the DSP to ARM return model against the local OS images.

The Rust constants (`dsp_return.rs`, `live_sy.rs`) are read from the sources and compared with

* operands of the SY1SY2 image's per frame voice loop, and
* literal words of `bank0_CODE.bin`, where the ARM holds the state codes it sends.

It does not check which stages set the idle bit, nor the comm index of the SY chip.

Only addresses of instructions are stored here, no firmware bytes or listing text. The image is the
local, git-ignored `target/fw_unpacked/bank0_CODE.bin` (OS v1.66); without it the tool prints
`SKIPPED` and exits 0. Evidence: `docs/research/lle-assumption-audit.md` section 6.

    python tools/check_sy_return.py [bank0_CODE.bin]
"""

from __future__ import annotations

import re
import struct
import sys
from pathlib import Path

import ns4_dsp_images
import ns4_dsp_raw
import sharc_visa

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CODE = ROOT / "target/fw_unpacked/bank0_CODE.bin"
SOURCES = ("crates/nord-arm/src/machine/dsp_return.rs", "crates/nord-sharc/src/runner/live_sy.rs")
SY_INDEX = 3  # download order of the images

# short word address of each instruction the check reads (SY image of v1.66)
LOOP_BASE = 0x1C070E  # I3 = first record pointer
LOOP_STRIDE = 0x1C0711  # M5 = stride
LOOP_COUNT = 0x1C071F  # DO ... LCNTR = voices
STAGE_WRITE = 0x1C07AE  # DM(-18, I3) = stage A
IDLE_MASK_ZERO = 0x1C0719
RELEASE_MASK_ZERO = 0x1C071C
IDLE_MASK_SET = 0x1C07C9
RELEASE_MASK_SET = 0x1C0848


def rust_const(text: str, name: str) -> list[int] | None:
    """The integer or integer list of `const NAME`, or None."""
    m = re.search(rf"const {name}: [^=]+= \[?([^\];]+)\]?;", text)
    if not m:
        return None
    return [int(v.strip().replace("_", ""), 0) for v in m.group(1).split(",") if v.strip()]


def state_word(text: str) -> int | None:
    """`STATE_WORD`, written in the source as `REC_BASE + offset`, or None."""
    m = re.search(r"const STATE_WORD: [^=]+= REC_BASE \+ (\w+);", text)
    base = rust_const(text, "REC_BASE")
    return base[0] + int(m.group(1), 0) if m and base else None


def operand(text: str) -> int:
    """The last number of a decoded instruction, signed."""
    nums = re.findall(r"-?(?:0x[0-9a-fA-F]+|\d+)", text)
    return int(nums[-1], 0)


def decode_at(sram: bytes, short_word: int) -> str:
    """Decoded text of the instruction that starts at `short_word`."""
    parcels = sharc_visa.parcels_le(sram[2 * short_word : 2 * short_word + 6])
    _, length = sharc_visa.classify(parcels[0], parcels[1])
    return sharc_visa.decode(parcels[:length])


def dm_operand(text: str) -> int:
    """The address inside the first `DM(...)` of a decoded instruction (first index or absolute)."""
    m = re.search(r"DM\(\s*(-?(?:0x[0-9a-fA-F]+|\d+))", text)
    if not m:
        raise ValueError(f"no DM operand in {text!r}")
    v = int(m.group(1), 0)
    return v - (1 << 32) if v >= 1 << 31 else v


def measure(sram: bytes) -> dict[str, list[int]]:
    """The values the SY image states."""
    stride = operand(decode_at(sram, LOOP_STRIDE))
    base = operand(decode_at(sram, LOOP_BASE)) + dm_operand(decode_at(sram, STAGE_WRITE))
    idle = dm_operand(decode_at(sram, IDLE_MASK_SET))
    release = dm_operand(decode_at(sram, RELEASE_MASK_SET))
    if dm_operand(decode_at(sram, IDLE_MASK_ZERO)) != idle:
        raise ValueError("the loop zeroes another idle mask")
    if dm_operand(decode_at(sram, RELEASE_MASK_ZERO)) != release:
        raise ValueError("the loop zeroes another release mask")
    return {
        "VOICES": [operand(decode_at(sram, LOOP_COUNT))],
        "STATE_BASE": [base],
        "STATE_STRIDE": [stride],
        "REC_STRIDE": [stride],
        "IDLE_MASK": [idle],
        "RELEASE_MASK": [release],
    }


def arm_holds(code: bytes, value: int) -> bool:
    """Whether `value` is a word of the ARM code image."""
    needle = struct.pack("<I", value)
    at = code.find(needle)
    while at >= 0 and at % 4:
        at = code.find(needle, at + 1)
    return at >= 0


def compare(code: bytes, sources: list[str], measured: dict[str, list[int]]) -> list[str]:
    """Mismatches, one line each."""
    text = "\n".join(sources)
    bad = []
    for name, want in measured.items():
        # every file that declares the name has to agree, not only the first one
        found = [v for v in (rust_const(s, name) for s in sources) if v is not None]
        if not found:
            bad.append(f"{name}: not in the sources, image {want}")
        bad += [f"{name}: source {got}, image {want}" for got in found if got != want]
    words = [w for w in (state_word(s) for s in sources) if w is not None]
    if "STATE_BASE" in measured and words != measured["STATE_BASE"]:
        bad.append(f"STATE_WORD: source {words}, image {measured['STATE_BASE']}")
    states = ("STATE_IDLE", "STATE_RESET", "STATE_PREPARE", "STATE_GO")
    for name in states:
        got = rust_const(text, name)
        if got is None or not arm_holds(code, got[0]):
            bad.append(f"{name}: {got} is not a word of the ARM image")
    for name, members in (("IDLE_STATES", states[:2]), ("BUSY_STATES", states[2:])):
        want = [(rust_const(text, m) or [None])[0] for m in members]
        if rust_const(text, name) != want:
            bad.append(f"{name}: differs from {', '.join(members)}")
    return bad


def sy_image(code: bytes) -> bytes:
    """Flat SRAM image of the SY chip, cut out of the ARM code image."""
    off, length = ns4_dsp_images.find_chain(code)[SY_INDEX]
    return ns4_dsp_raw.sram_image(code[off : off + length])


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    path = Path(args[0]) if args else DEFAULT_CODE
    if not path.is_file():
        print(f"SKIPPED: {path} is not there")
        return 0
    code = path.read_bytes()
    sources = [(ROOT / s).read_text(encoding="utf-8") for s in SOURCES]
    measured = measure(sy_image(code))
    bad = compare(code, sources, measured)
    for line in bad:
        print(line)
    if bad:
        return 1
    print(f"ok: {len(measured) + 7} SY constants agree with the images")
    return 0


if __name__ == "__main__":
    sys.exit(main())
