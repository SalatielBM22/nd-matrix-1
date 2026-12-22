#!/usr/bin/env python3
"""B3 tonewheel leakage and Click Level of the real ARM code against a closed form.

The ARM keeps 79 integer drawbar weights per sender object and, before sending them to the DSP,
adds a leakage sum (`0xC00BD9E0`, Tonewheel Mode) and multiplies by a curve (`0xC00C25EC`, Click
Level). This tool runs both routines of the user's own image and compares them with the law of
`crates/nord-core/src/organ/b3_wheel_law.rs`. It writes nothing of the firmware: the output is
error figures and levels.

    uv run --with unicorn python tools/arm_b3_wheel_law.py verify \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin
    uv run --with unicorn python tools/arm_b3_wheel_law.py keydown  ...  # High against Normal
    python tools/arm_b3_wheel_law.py locate target/fw_unpacked/bank0_CODE.bin [more images]

`verify` and `keydown` use OS v1.66 addresses. Research: `docs/research/organ-bleed-click.md`.
"""

from __future__ import annotations

import argparse
import math
import random
import struct
import sys
from collections.abc import Sequence
from pathlib import Path

LOAD_BASE = 0xC0000000
SLOTS = 79
# VERIFIED (disassembly 0xC00BDABC..0xC00BDBE4, `verify`): shift and source reach per mode.
MODES = {0: None, 1: (14, 12), 2: (12, SLOTS)}
# VERIFIED (`locate`): file offsets of the matrix (79 x 79 bytes) and the High curve (79 doubles).
OFFSETS = {"v1.66": (0x2B18B4, 0x2B0908), "v1.68": (0x2B1C1C, 0x2B0C70)}
MATRIX_FNV = 0x8B84C2B6B9EF4ED3
CURVE_FNV = 0xCCAFDE3131E53C65

# ARM v1.66 addresses, VERIFIED by the runs of this tool.
LEAK_UPDATE = 0xC00BD9E0
CLICK_APPLY = 0xC00C25EC
CLICK_OBJECT_PTR = 0xC055F4B4
SENDER_COUNT = 0xC055F500
SENDERS = 0xC055F504
# VERIFIED (disassembly of the handler 0xC011CB60 cases 0x8D / 0x8E): edit value -> ARM mode.
TONEWHEEL_MAP_PTR = 0xC02BBC30
CLICK_MAP_PTR = 0xC02BC66C
# DM window of the drawbar item of engine set 0 (`tools/arm_organ_weights.py` siblings).
WINDOW_DM = 0x951F1


def fnv1a64(data: bytes) -> int:
    h = 0xCBF29CE484222325
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def locate(code: bytes) -> str | None:
    """The OS version whose offsets hold both tables, else None."""
    for name, (m, c) in OFFSETS.items():
        matrix, curve = code[m : m + SLOTS * SLOTS], code[c : c + SLOTS * 8]
        if fnv1a64(matrix) == MATRIX_FNV and fnv1a64(curve) == CURVE_FNV:
            return name
    return None


def leak(matrix: bytes, main: Sequence[int], mode: int) -> list[int]:
    """The integer leakage sum the ARM adds to `main` (`matrix[source * 79 + destination]`)."""
    law = MODES[mode]
    if law is None:
        return [0] * SLOTS
    shift, reach = law
    return [
        sum(matrix[j * SLOTS + i] * main[j] for j in range(max(0, i - reach), SLOTS)) >> shift
        for i in range(SLOTS)
    ]


def float_leak(matrix: bytes, main: Sequence[int], mode: int) -> list[float]:
    """The same sum without the integer truncation (what the Rust core computes)."""
    law = MODES[mode]
    if law is None:
        return [0.0] * SLOTS
    shift, reach = law
    return [
        sum(matrix[j * SLOTS + i] * main[j] for j in range(max(0, i - reach), SLOTS)) / (1 << shift)
        for i in range(SLOTS)
    ]


def db(x: float) -> float:
    return 20 * math.log10(x) if x > 0 else float("-inf")


def _emulator(code: Path, sram: Path, cache: Path | None):  # pragma: no cover - firmware
    import arm_edit_capture as aec

    return aec.settled_emulator(code, sram, cache)


def verify(args: argparse.Namespace) -> None:  # pragma: no cover - needs the firmware
    import arm_steady as ast

    image = args.code.read_bytes()
    m_off, c_off = OFFSETS["v1.66"]
    matrix = image[m_off : m_off + SLOTS * SLOTS]
    curve = struct.unpack_from(f"<{SLOTS}d", image, c_off)
    emu, blob = _emulator(args.code, args.sram, args.cache)
    r = emu.read32
    for name, ptr, want in (
        ("Tonewheel Mode", TONEWHEEL_MAP_PTR, (0, 1, 2)),
        ("Click Level", CLICK_MAP_PTR, (1, 2)),
    ):
        got = tuple(r(ptr + 4 * i) for i in range(len(want)))
        print(f"{name} edit value -> ARM mode: {got}")
    sender = r(r(SENDERS) + 0x34)
    print(f"senders {r(SENDER_COUNT)}, set 0 base {r(sender + 8)} count {r(sender + 12)}")
    main_ptr, leak_ptr = r(sender + 0x10), r(sender + 0x14)

    def reset() -> None:
        ast.restore(emu, blob)
        emu.install_dsp_ports()

    def poke(values: Sequence[int]) -> None:
        for i, v in enumerate(values):
            emu.write32(main_ptr + 4 * i, v)
            emu.write32(leak_ptr + 4 * i, 0x7FFFFFFF)

    def words() -> list[int]:
        raw = emu.uc.mem_read(leak_ptr, 4 * SLOTS)
        return list(struct.unpack(f"<{SLOTS}i", bytes(raw)))

    rng = random.Random(1)
    vectors = [[rng.randrange(0, 1 << 19) for _ in range(SLOTS)] for _ in range(args.vectors)]
    vectors += [[(1 << 20) if i == j else 0 for i in range(SLOTS)] for j in range(0, SLOTS, 13)]
    for mode in (0, 1, 2):
        differing, worst = 0, 0.0
        for vec in vectors:
            reset()
            emu.write32(sender + 0x1C, mode)
            poke(vec)
            ast.call_preserving(emu, LEAK_UPDATE, sender)
            got = words()
            differing += sum(a != b for a, b in zip(got, leak(matrix, vec, mode), strict=True))
            for g, f in zip(got, float_leak(matrix, vec, mode), strict=True):
                worst = max(worst, abs(g - f))
        print(
            f"mode {mode}: {len(vectors)} vectors, {differing} differing words (integer law); "
            f"float law within {worst:.3f} of an ARM integer unit (2^-23)"
        )
    click = r(CLICK_OBJECT_PTR)
    for mode, high in ((1, False), (2, True)):
        reset()
        poke([1 << 20] * SLOTS)
        for i in range(SLOTS):
            emu.write32(leak_ptr + 4 * i, 0)
        emu.clear_messages()
        ast.call_preserving(emu, CLICK_APPLY, click, 0, mode)
        sent = {
            m.dm_word - WINDOW_DM: struct.unpack("<f", struct.pack("<I", m.word2))[0]
            for m in emu.messages
            if m.path == 2 and WINDOW_DM <= m.dm_word < WINDOW_DM + SLOTS
        }
        gains = [sent[i] / ((1 << 20) / 2**23) for i in range(SLOTS)]
        want = curve if high else [1.0] * SLOTS
        error = max(abs(g - w) for g, w in zip(gains, want, strict=True))
        print(
            f"click mode {mode}: {len(sent)} slots, max gain error {error:.1e}, "
            f"gain {db(min(gains)):.2f}..{db(max(gains)):.2f} dB"
        )


def keydown(args: argparse.Namespace) -> None:  # pragma: no cover - needs the firmware
    import arm_keydown as kd
    import arm_steady as ast
    import arm_zone_capture as zc

    setup = zc.prepare(args.code, args.sram, args.cache)
    emu = setup.rig.emu

    def run(mode: int, note: int):
        setup.fresh()
        emu.clear_messages()
        ast.call_preserving(emu, CLICK_APPLY, emu.read32(CLICK_OBJECT_PTR), 0, mode)
        setup.rig.tick(20)
        setup.rig.send(kd.note_on(note, 100))
        on = setup.rig.tick(args.ticks)
        setup.rig.send(kd.note_off(note))
        return on + setup.rig.tick(args.ticks)

    for note in (36, 60, 96):
        normal, high = run(1, note), run(2, note)
        same = [(t, m.dm_word) for t, m in normal] == [(t, m.dm_word) for t, m in high]
        ratios = []
        for (_, a), (_, b) in zip(normal, high, strict=False):
            x = struct.unpack("<f", struct.pack("<I", a.word2))[0]
            if a.word2 != b.word2 and abs(x) > 1e-3:
                ratios.append(struct.unpack("<f", struct.pack("<I", b.word2))[0] / x)
        print(
            f"note {note}: {len(normal)} / {len(high)} messages, same ticks and addresses: {same}, "
            f"{len(ratios)} values differ, High/Normal {db(min(ratios)):.2f}..{db(max(ratios)):.2f}"
            f" dB, ticks {sorted({t for t, _ in normal})}"
        )


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("locate")
    p.add_argument("images", nargs="+", type=Path)
    for name in ("verify", "keydown"):
        p = sub.add_parser(name)
        p.add_argument("code", type=Path)
        p.add_argument("sram", type=Path)
        p.add_argument("--cache", type=Path)
        p.add_argument("--vectors", type=int, default=40)
        p.add_argument("--ticks", type=int, default=100)
    args = ap.parse_args(argv)
    if args.cmd == "locate":
        for path in args.images:
            print(f"{path}: {locate(path.read_bytes()) or 'not found'}")
    elif args.cmd == "verify":  # pragma: no cover
        verify(args)
    else:  # pragma: no cover
        keydown(args)
    return 0


if __name__ == "__main__":
    sys.exit(main())
