#!/usr/bin/env python3
"""Reproducible checks behind `docs/research/keybed-link.md` (audit row A02), OS v1.66 only.

Decodes, from a local `bank0_CODE.bin` (never committed, D20 / D128), two facts of the host
firmware and prints derived values only:

* the UART2 receive set-up routine (`0xC0067820..0xC00678A8`): the register stores that give the
  baud divisor, the FIFO control and the line control;
* the MIDI parser's note-on handler (`0xC008DA20..0xC008DA44`): a note-on with velocity 0 is
  forwarded as a note-off with a fixed release velocity.

    python -I tools/arm_keybed_link.py target/fw_unpacked/bank0_CODE.bin

Needs `capstone` (`uv run --with capstone ...`).
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

import arm_layout as al

LOAD_BASE = 0xC0000000
# VERIFIED (disassembly of v1.66): the UART2 branch of the driver constructor `0xC00677B0`.
UART2_INIT = (0xC0067820, 0xC00678A8)
# VERIFIED (same): the `0x90` case of the parser `0xC008D448`.
NOTE_ON_CASE = (0xC008DA20, 0xC008DA44)
# TI 16550 register offsets (UART TRM): FCR, LCR, DLL, DLH.
FCR, LCR, DLL, DLH = 0x08, 0x0C, 0x20, 0x24
# ASSUMED: UART clock = PLL0 SYSCLK2 = ARM clock / 2 at the 456 MHz speed grade, 16x oversampling
# (MDR untouched by the firmware). Nothing in the image fixes the clock; a scope on the MIDI line
# or the PLL0 multiplier store would (docs/research/keybed-link.md A1).
UART_CLOCK_HZ = 228_000_000


def _disasm(code: bytes, start: int, end: int):
    import capstone

    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
    md.detail = False
    return list(md.disasm(code[start - LOAD_BASE : end - LOAD_BASE], start))


def _imm(op: str) -> int:
    return int(op.lstrip("#"), 0)


def uart_register_stores(code: bytes, window: tuple[int, int] = UART2_INIT) -> dict[int, int]:
    """`{register offset: last constant stored}` of the set-up routine.

    Follows `mov rN, #imm` and `ldr rN, [pc, #off]` (literal pool) and records every
    `str rN, [rM, #off]` whose source is a known constant.
    """
    regs: dict[str, int] = {}
    stores: dict[int, int] = {}
    for i in _disasm(code, *window):
        ops = [o.strip() for o in i.op_str.split(",")]
        if i.mnemonic == "mov" and len(ops) == 2 and ops[1].startswith("#"):
            regs[ops[0]] = _imm(ops[1])
        elif i.mnemonic == "ldr" and ops[1].startswith("[pc"):
            off = _imm(ops[2].rstrip("]")) if len(ops) > 2 else 0
            at = i.address + 8 + off - LOAD_BASE
            regs[ops[0]] = struct.unpack_from("<I", code, at)[0]
        elif i.mnemonic == "str" and ops[0] in regs and ops[1] != "[r0" and len(ops) > 2:
            # `[r0, ...]` is the driver object, not the UART window
            stores[_imm(ops[2].rstrip("]!"))] = regs[ops[0]]
    return stores


def baud(stores: dict[int, int], clock_hz: int = UART_CLOCK_HZ) -> float:
    """Baud rate of the stored divisor at 16x oversampling."""
    divisor = stores[DLL] | stores[DLH] << 8
    return clock_hz / (16 * divisor)


def frame_bits(lcr: int) -> int:
    """Bits per character on the line: start, data (LCR bits 1..0 + 5), parity, stop (1 or 2)."""
    data = (lcr & 3) + 5
    parity = 1 if lcr & 0x08 else 0
    stop = 2 if lcr & 0x04 else 1
    return 1 + data + parity + stop


def zero_velocity_release(code: bytes, window: tuple[int, int] = NOTE_ON_CASE) -> dict[str, int]:
    """Constants of the `0x90` case: vtable slots of note-on / note-off and the release velocity.

    The case tests the velocity byte (`cmp r4, #0`); zero loads slot `+4` (note-off) and passes the
    constant in `r3`. Non-zero branches to a block that calls slot `+0` (note-on).
    """
    out: dict[str, int] = {}
    for i in _disasm(code, *window):
        ops = [o.strip() for o in i.op_str.split(",")]
        if i.mnemonic == "cmp" and ops[0] == "r4" and ops[1] == "#0":
            out["tests_velocity_zero"] = 1
        elif i.mnemonic == "ldr" and ops[0] == "r4" and "#4]" in i.op_str:
            out["note_off_slot"] = 4
        elif i.mnemonic == "mov" and ops[0] == "r3" and ops[1].startswith("#"):
            out["release_velocity"] = _imm(ops[1])
    return out


# Titles and messages of the keyboard error popup (table at `0xC05298A4`): the keybed has a
# calibration storage that the main CPU reads and writes.
NUL = bytes(1)
KEYBOARD_STRINGS = (
    b"Keyboard Error",
    b"Storage Wr Protected",
    b"Not Calibrated",
    b"Unsupported Version",
    b"Invalid Calibration",
    b"Storage Rd Failure",
    b"Storage Wr Failure",
    b"Fatar SL",
    b"Keyboard Curve",
)


def keyboard_strings(code: bytes) -> dict[str, int]:
    """`{text: address of the first occurrence}` of the keybed strings found in the image."""
    out: dict[str, int] = {}
    for text in KEYBOARD_STRINGS:
        # a title and its message share one string (title, newline, message): a text ends
        # at a NUL or at the newline between the two
        hits = [at for end in (NUL, b"\n") if (at := code.find(text + end)) >= 0]
        if hits:
            out[text.decode()] = LOAD_BASE + min(hits)
    return out


def report(code: bytes) -> dict[str, object]:
    s = uart_register_stores(code)
    return {
        "dll": s[DLL],
        "dlh": s[DLH],
        "divisor": s[DLL] | s[DLH] << 8,
        "baud_at_228mhz": baud(s),
        "fcr": s[FCR],
        "lcr": s[LCR],
        "bits_per_char": frame_bits(s[LCR]),
        "note_on_zero_velocity": zero_velocity_release(code),
        "keyboard_strings": {k: hex(v) for k, v in keyboard_strings(code).items()},
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("code", type=Path, help="bank0_CODE.bin of OS v1.66")
    args = ap.parse_args(argv)
    code = args.code.read_bytes()
    al.bind(code)  # v1.68: translate the module level v1.66 addresses (arm_layout)
    for k, v in report(code).items():
        print(f"{k}: {v}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
