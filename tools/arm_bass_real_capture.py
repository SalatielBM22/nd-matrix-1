#!/usr/bin/env python3
"""Key-down partials of the B3 Bass on the real note-on path, and its level parts (OQ90).

On the booted ARM harness, with the Bass object's own level update run for a pair of drawbar
positions (`arm_bass_drawbars.py`), plays every key alone and records the partials of its note-on:
each one is a generator weight word followed by a window word. It also reads the level arrays for
all 81 pairs, checks that a weight word is linear in its level, and compares chords with the sum of
their keys.

    uv run --with unicorn --with capstone python tools/arm_bass_real_capture.py \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin KEYDOWN.snap \
        --keys docs/research/data/bass-real-keys.csv \
        --levels docs/research/data/bass-real-levels.csv

The addresses are OS v1.66. The snapshot path is a local cache of the booted harness (created
when missing, never committed). Voice records and the key-up are not captured. Research:
`docs/research/organ-bass-real-path.md`.
"""

from __future__ import annotations

import argparse
import struct
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import NamedTuple

import arm_bass_drawbars as bd

# VERIFIED (run): the ranges the Bass note-on writes (generator weights, the two windows, one gain
# word per window). Wheel note of the generator word at `GEN_BASE` is 36.
GEN_BASE, GEN_END = 0x95100, 0x951F1
W1_BASE, W2_BASE, W2_END = 0x951F1, 0x95241, 0x952A0
GAINS = (0xB44C9, 0xB44CB)
FIRST_WHEEL_AT, FIRST_WHEEL = 0x95122, 36
PNO = "PNO"
KEYS = range(24, 109)
FULL = (8, 8)
CHORDS = ((36, 48), (36, 43), (48, 36), (36, 40, 43))


class Partial(NamedTuple):
    """One partial of a key-down: generator wheel and weight, window (1 or 2), index and weight."""

    wheel: int
    wheel_weight: float
    window: int
    index: int
    weight: float


def f32(bits: int) -> float:
    return struct.unpack("<f", struct.pack("<I", bits))[0]


def f32_bits(value: float) -> int:
    return struct.unpack("<I", struct.pack("<f", value))[0]


def window_of(address: int) -> tuple[int, int] | None:
    """`(window, index)` of a window word, `None` otherwise."""
    if W1_BASE <= address < W2_BASE:
        return 1, address - W1_BASE
    if W2_BASE <= address < W2_END:
        return 2, address - W2_BASE
    return None


def partials(stream: Sequence[tuple[int, int]]) -> tuple[list[Partial], dict[int, float]]:
    """Partials and gain words of one note-on, from its `(address, bits)` writes in order.

    A generator word belongs to the next window word; a window word with none is an error. The
    ARM writes window words accumulated, so the weight of a partial is what it adds to its word
    (from 0); the generator word is taken as written.
    """
    out: list[Partial] = []
    gains: dict[int, float] = {}
    pending: tuple[int, float] | None = None
    held: dict[int, float] = {}
    for address, bits in stream:
        where = window_of(address)
        if address in GAINS:
            gains[address] = f32(bits)
        elif GEN_BASE <= address < GEN_END:
            pending = (FIRST_WHEEL + address - FIRST_WHEEL_AT, f32(bits))
        elif where:
            if pending is None:
                raise ValueError(f"window word {address:#x} without a generator word")
            out.append(Partial(*pending, *where, f32(bits) - held.get(address, 0.0)))
            held[address] = f32(bits)
            pending = None
    return out, gains


def windows(stream: Sequence[tuple[int, int]]) -> dict[int, float]:
    """Last value of every window word of `stream`."""
    return {a: f32(b) for a, b in stream if window_of(a)}


def shape(found: Sequence[Partial], key: int) -> list[tuple[int, int, int]]:
    """`(window, wheel - key, index - (key - 24))` of each partial."""
    return [(p.window, p.wheel - key, p.index - (key - 24)) for p in found]


def level_parts(table: dict[tuple[int, int], list[int]]) -> list[tuple[int, list[int], list[int]]]:
    """`(base, part of 16', part of 8')` per entry of `table[(sixteen, eight)]`, parts by position.

    Raises when some pair is not the sum of its two parts.
    """
    positions = sorted({a for a, _ in table})
    out = []
    for i in range(len(table[0, 0])):
        base = table[0, 0][i]
        sixteen = [table[p, 0][i] - base for p in positions]
        eight = [table[0, p][i] - base for p in positions]
        for (a, b), levels in table.items():
            if levels[i] != base + sixteen[a] + eight[b]:
                raise ValueError(f"entry {i} at {(a, b)} is not the sum of its parts")
        out.append((base, sixteen, eight))
    return out


def linearity_error(
    one: Sequence[Partial],
    one_levels: Sequence[int],
    other: Sequence[Partial],
    other_levels: Sequence[int],
) -> float:
    """Largest difference of weight per level unit between two captures of one key.

    A weight at level zero breaks the proportional model, so it counts as `inf`.
    """
    errors = []
    for p, a, q, b in zip(one, one_levels, other, other_levels, strict=True):
        if (not a and p.weight) or (not b and q.weight):
            errors.append(float("inf"))
        elif a and b:
            errors.append(abs(p.weight / a - q.weight / b))
    return max(errors, default=0.0)


def sum_error(
    chord: dict[int, float], singles: Sequence[dict[int, float]], tolerance: float = 1e-6
) -> tuple[int, float]:
    """Window words where the chord differs from the sum of its keys, and the largest difference."""
    addresses = set(chord).union(*singles)
    diffs = [abs(chord.get(a, 0.0) - sum(s.get(a, 0.0) for s in singles)) for a in addresses]
    off = [d for d in diffs if d > tolerance]
    return len(off), max(diffs, default=0.0)


def key_lines(rows: dict[int, tuple[list[Partial], dict[int, float]]]) -> list[str]:
    out = ["key,entry,wheel,wheel_weight_bits,window,index,weight_bits"]
    for key, (found, _gains) in sorted(rows.items()):
        out += [
            f"{key},{n},{p.wheel},{f32_bits(p.wheel_weight):#010x},{p.window},{p.index},"
            f"{f32_bits(p.weight):#010x}"
            for n, p in enumerate(found)
        ]
    return out


def level_lines(parts: Sequence[tuple[int, list[int], list[int]]]) -> list[str]:
    out = ["entry,drawbar,position,level"]
    for entry, (base, sixteen, eight) in enumerate(parts):
        out.append(f"{entry},base,0,{base}")
        out += [f"{entry},16,{p},{v}" for p, v in enumerate(sixteen)]
        out += [f"{entry},8,{p},{v}" for p, v in enumerate(eight)]
    return out


class Capture:  # pragma: no cover - needs the firmware
    """The Bass object of the booted harness, one note-on per restore."""

    def __init__(self, code: Path, sram: Path, cache: Path) -> None:
        self.bass = bd.Bass(code, sram, cache, 36)

    def arm(self, pair: tuple[int, int]) -> None:
        h = self.bass.h
        h.restore()
        self.bass.set_positions(*pair)
        self.bass.update()

    def note(self, key: int, pair: tuple[int, int] = FULL, held: tuple[int, ...] = ()):
        """`(address, bits)` writes of the note-on of `key` (after `held`), and the levels."""
        import arm_keydown as kd

        self.arm(pair)
        levels = sum(self.bass.levels(), [])
        setup = self.bass.h.setup
        setup.freeze()
        setup.reset()
        stream: list[tuple[int, int]] = []
        for k in (*held, key):
            setup.rig.send(kd.note_on(k, 100))
            stream += [(m.dm_word, m.word2) for _t, m in setup.rig.tick(120) if m.chip == PNO]
        return stream, levels


def run(
    code: Path, sram: Path, cache: Path, keys_csv: Path, levels_csv: Path
) -> list[str]:  # pragma: no cover
    c = Capture(code, sram, cache)
    table = {}
    for a in bd.POSITIONS:
        for b in bd.POSITIONS:
            c.arm((a, b))
            table[a, b] = sum(c.bass.levels(), [])
    levels_csv.write_text("\n".join(level_lines(level_parts(table))) + "\n", encoding="utf-8")

    rows, singles, lines = {}, {}, []
    for key in KEYS:
        stream, _ = c.note(key)
        rows[key] = partials(stream)
        singles[key] = windows(stream)
    keys_csv.write_text("\n".join(key_lines(rows)) + "\n", encoding="utf-8")
    shapes: dict[tuple, list[int]] = {}
    for key, (found, _g) in rows.items():
        shapes.setdefault(tuple(shape(found, key)), []).append(key)
    for s, keys in shapes.items():
        lines.append(f"shape {list(s)}: {len(keys)} keys {keys[0]}..{keys[-1]}")
    for key in (36, 60, 84):
        stream, low = c.note(key, (4, 4))
        full = table[FULL]
        lines.append(
            f"key {key}: weight per level, 8/8 against 4/4, differs by at most "
            f"{linearity_error(rows[key][0], full, partials(stream)[0], low):.3g}"
        )
        gains = rows[key][1]
        for gain, window in zip(GAINS, (1, 2), strict=True):
            total = sum(p.weight for p in rows[key][0] if p.window == window)
            lines.append(f"key {key}: gain {gain:#x} = {gains.get(gain)} window sum {total}")
    for chord in CHORDS:
        stream, _ = c.note(chord[-1], held=chord[:-1])
        state = windows(stream)
        count, worst = sum_error(state, [singles[k] for k in chord])
        lines.append(
            f"chord {chord}: {count} window words differ from the sum by over 1e-6, largest "
            f"{worst:.4g}, smallest weight of its keys "
            f"{min(p.weight for k in chord for p in rows[k][0]):.4g}"
        )
        written = dict(stream)
        for gain, base, end in zip(GAINS, (W1_BASE, W2_BASE), (W2_BASE, W2_END), strict=True):
            total = sum(v for a, v in state.items() if base <= a < end)
            lines.append(
                f"chord {chord}: gain {gain:#x} = {f32(written[gain]):.6g}, "
                f"window sum / 4 = {total / 4:.6g}"
            )
    return lines


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("code", type=Path)
    p.add_argument("sram", type=Path)
    p.add_argument("cache", type=Path)
    p.add_argument("--keys", type=Path, required=True)
    p.add_argument("--levels", type=Path, required=True)
    return p


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    a = build_parser().parse_args(argv)
    print("\n".join(run(a.code, a.sram, a.cache, a.keys, a.levels)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
