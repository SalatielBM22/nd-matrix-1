#!/usr/bin/env python3
"""The Vox weight queue: a model of its order and ticks, checked against an ARM run.

`verify` boots the `arm_zone_capture` rig with the Vox model, gives every level slot a distinct
power of two, presses and releases one key for each of the 127 combinations of the seven drawbar
slot groups and compares every weight message (tick, row, running sum) with `predict`.

    python tools/arm_vox_queue.py verify target/fw_unpacked/bank0_CODE.bin \\
        target/fw_unpacked/bank0_SRAM.bin --cache target/keydown.snap

Result: `docs/research/organ-vox-queue.md`. Needs `unicorn` and the unpacked firmware (about half
an hour of CPU).
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

SLOT_OFFSETS = (0, 7, 12, 19, 19, 24, 24, 28, 31, 31, 36, 36, 36, 40, 40, 43, 48, 48, 52, 60)
GROUPS = ((0,), (2,), (5,), (10,), (3, 13), (8, 11, 16), (15, 17, 18, 19))
ROW_BASE, ROWS = 0x95E46, 96
DRAIN_PERIOD = 30
# ticks of the first message and of the first drain, key-down and key-up
ON_TICKS, OFF_TICKS = (3, 17), (1, 7)


def row_of(note: int, slot: int) -> int:
    """DSP row of a slot: `note - 36 + offset`, folded by octaves into 0..95."""
    row = note - 36 + SLOT_OFFSETS[slot]
    while row < 0:
        row += 12
    while row >= ROWS:
        row -= 12
    return row


def position_tick(position: int, count: int, first: int, drain: int) -> int:
    """Tick of message `position` of `count`."""
    if position == 0:
        return first
    lead = 2 if count <= 8 else 3
    return drain + DRAIN_PERIOD * min(max(position - lead, 0), 5)


def row_order(slots: list[int], note: int) -> list[int]:
    """Rows of the key-down messages in send order (the slot order list, rotated by the note)."""
    count = len(slots)
    mask = (1 << (count.bit_length() - 1)) - 1
    out = [0] * count
    for i, slot in enumerate(sorted(slots)):
        out[(i + (note & mask)) % count] = row_of(note, slot)
    return out


def predict(slots: list[int], note: int) -> tuple[list[tuple], list[tuple]]:
    """`(tick, row, sum)` of the key-down and key-up messages; slot `s` has level `1 << s`."""
    rows = row_order(slots, note)
    held: dict[int, int] = {}
    out = []
    for up, order, ticks in ((False, rows, ON_TICKS), (True, rows[::-1], OFF_TICKS)):
        queue: dict[int, list[int]] = {}
        for slot in sorted(slots):
            queue.setdefault(row_of(note, slot), []).append(1 << slot)
        messages = []
        for position, row in enumerate(order):
            level = queue[row].pop(0)
            held[row] = held.get(row, 0) + (-level if up else level)
            messages.append((position_tick(position, len(rows), *ticks), row, held[row]))
        out.append(messages)
    return out[0], out[1]


def combos() -> list[list[int]]:
    """The slot lists of the 127 non-empty combinations of the drawbar groups."""
    return [[s for g in range(7) if c >> g & 1 for s in GROUPS[g]] for c in range(1, 128)]


def verify(code: Path, sram: Path, cache: Path | None) -> int:  # pragma: no cover - needs firmware
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import arm_keydown as kd
    import arm_zone_capture as zc

    setup = zc.prepare(code, sram, cache)
    setup.fresh()
    setup.keep({0})
    zc.install_organ_model(setup, 1, 0)
    setup.freeze()
    engine = zc.find_engine(setup)
    wait = 250  # a note-off 250 ticks after the note-on lands 7 ticks before a drain
    bad = 0
    for index, slots in enumerate(combos(), 1):
        note = 60 + index % 16
        setup.reset()
        for j in range(20):
            setup.emu.write32(engine + zc.LEVEL_OFFSET + 8 * j, (1 << j) if j in slots else 0)
        got = []
        for event in (kd.note_on(note, 100), kd.note_off(note)):
            setup.rig.send(event)
            got.append(
                [
                    (
                        t,
                        m.dm_word - ROW_BASE,
                        round(struct.unpack("<f", struct.pack("<I", m.word2))[0] * 2**23),
                    )
                    for t, m in setup.rig.tick(wait)
                    if 0 <= m.dm_word - ROW_BASE < ROWS
                ]
            )
        want = predict(slots, note)
        if tuple(got) != want:
            bad += 1
            print(f"note {note} slots {slots}: got {got} want {want}")
    print(f"{len(combos()) - bad} of {len(combos())} combinations match")
    return int(bad != 0)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("command", choices=["verify"])
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path)
    ns = ap.parse_args(argv)
    return verify(ns.image, ns.sram, ns.cache)


if __name__ == "__main__":
    sys.exit(main())
