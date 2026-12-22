#!/usr/bin/env python3
"""The per-key table the ARM builds from `\\0sty` bytes 79..88 (OQ77).

Reader `0xC01BBE4C` of the synth layer block sends 129 words to DM `0xB16C2`. This module holds the
law read off those words (`predict`) and checks it against the firmware on random field values.

    uv run --with unicorn --with capstone python tools/sty_env_table.py \\
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \\
        --cache target/keydown.snap --ns4b FACTORY.ns4b --member "Samp Lib/...nsmp4" --trials 200

VERIFIED (run, the command above, 300 trials): 38,696 of 38,700 words exact. The other 4 are one
step low in the top byte where the exact curve value is a whole number (float rounding, ASSUMED).
Bytes 85..87 (`floor`, the top byte) are a per-key velocity floor:
EMPIRICAL, PNO core 2 run in `docs/research/sample-style-chunk.md`. The names `release` (79..81)
and `attack` (82..84) are ASSUMED; no DSP reader of those two bytes was traced.
"""

from __future__ import annotations

import argparse
import math
import random
import struct
import sys
import zipfile
from fractions import Fraction
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import sty_apply_map as am

SENDER, TABLE_DM, WORDS = 0xC01BBE4C, 0xB16C2, 129
ANCHOR_KEYS = (40, 64, 88)
# Parsed-struct offsets of `sty` bytes 79..81, 82..84, 85..87 and the gate byte 88.
R_AT, A_AT, F_AT, GATE_AT = 0x128, 0x134, 0x140, 0x14C


def anchored(values: tuple[int, int, int], key: int, extrapolate: bool) -> int:
    """Floor of the piecewise-linear curve through `values` at the anchor keys."""
    low, mid, high = ANCHOR_KEYS
    if not extrapolate:
        key = min(max(key, low), high)
    a, b = (0, 1) if key < mid else (1, 2)
    slope = Fraction(values[b] - values[a], ANCHOR_KEYS[b] - ANCHOR_KEYS[a])
    return math.floor(values[a] + slope * (key - ANCHOR_KEYS[a]))


def predict(
    key: int,
    release: tuple[int, int, int],
    attack: tuple[int, int, int],
    floor: tuple[int, int, int],
    attack_on: bool,
) -> int:
    """Table word `key` (0..128): bytes `floor, attack, release - max(release), 0`."""
    mid = floor[1] - 64
    curve = anchored(tuple(v - 64 for v in floor), key, extrapolate=True)
    top = mid + min(max(curve - mid, -128), 127)  # the offset from the middle anchor saturates
    second = anchored(attack if attack_on else (0, 0, 0), key, extrapolate=False) - 64
    third = anchored(release, key, extrapolate=False) - max(release)
    return ((top & 0xFF) << 24) | ((second & 0xFF) << 16) | ((third & 0xFF) << 8)


def off_by(sent: int, expected: int) -> int:
    """Largest difference of any byte lane of two table words."""
    return max(abs((sent >> s & 0xFF) - (expected >> s & 0xFF)) for s in (0, 8, 16, 24))


def probe(
    ns: argparse.Namespace,
) -> tuple[int, int, int]:  # pragma: no cover - needs local firmware
    import arm_edit_capture as ec
    import arm_sample_probe as sp
    import arm_sy_voice as sy
    import unicorn

    with zipfile.ZipFile(ns.ns4b) as archive:
        data = archive.read(ns.member)
    objects: list[int] = []
    load = sp.load_sample

    def load_and_note(emu, *args):  # noqa: ANN001, ANN202
        emu.uc.hook_add(
            unicorn.UC_HOOK_CODE,
            lambda *_: objects.append(emu.reg(0) - am.STRUCT),
            begin=0xC01D2988,
            end=0xC01D2988,
        )
        return load(emu, *args)

    sp.load_sample = load_and_note
    setup, _store = sy.boot_sample_rig(ns.code, ns.sram, ns.cache, data)
    emu = setup.emu
    lay = emu.read32(sp.SYNTH_LAYER_TABLE)
    block, parsed = lay + am.BLOCK, objects[0] + am.STRUCT
    base = bytes(emu.uc.mem_read(parsed, am.STRUCT_LEN))
    layer = bytes(emu.uc.mem_read(lay, 0x1000))
    rng = random.Random(1)
    bad = worst = 0
    for _ in range(ns.trials):
        release, attack, floor = (tuple(rng.randrange(128) for _ in range(3)) for _ in range(3))
        gate = rng.randrange(2)
        emu.uc.mem_write(lay, layer)
        emu.uc.mem_write(parsed, base)
        for start, values in ((R_AT, release), (A_AT, attack), (F_AT, floor)):
            emu.uc.mem_write(parsed + start, struct.pack("<3I", *values))
        emu.uc.mem_write(parsed + GATE_AT, struct.pack("<I", gate))
        ec.ast.call_preserving(emu, am.APPLY, block, parsed, max_insns=5_000_000)
        emu.clear_messages()
        ec.ast.call_preserving(emu, SENDER, block, max_insns=5_000_000)
        sent: dict[tuple[str, int], dict[int, int]] = {}
        for m in emu.messages:
            sent.setdefault((m.chip, m.core), {})[m.dm_word] = m.word2
        for k in range(WORDS):
            expected = predict(k, release, attack, floor, bool(gate))
            differences = [
                off_by(words.get(TABLE_DM + k, -1), expected)
                for words in sent.values()
                if words.get(TABLE_DM + k, -1) != expected
            ]
            if differences or not sent:
                bad += 1
                worst = max([worst, *differences]) if sent else 255
    return bad, ns.trials * WORDS, worst


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs local firmware
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path, required=True)
    ap.add_argument("--ns4b", type=Path, required=True)
    ap.add_argument("--member", required=True)
    ap.add_argument("--trials", type=int, default=200)
    bad, total, worst = probe(ap.parse_args(argv))
    print(f"{bad} mismatches of {total} words, largest byte difference {worst}")
    return int(worst > 1)


if __name__ == "__main__":
    sys.exit(main())
