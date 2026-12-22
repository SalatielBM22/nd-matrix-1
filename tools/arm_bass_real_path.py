#!/usr/bin/env python3
"""Do the organ drawbar records drive a real note-on? B3 against B3 Bass (OQ90).

A MIDI note-on on the booted ARM harness, after poking a registration into one organ record and
running its record update. Prints how many weight words change. For every item the note-on calls
(`0xC00BF890`) it also prints which words change when the item's high key (`+0x10`) is 0 or 62
(a key above it is out of the item's range; `arm_bass_drawbars.py` probes the drawbar levels).

    uv run --with unicorn --with capstone python tools/arm_bass_real_path.py \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin KEYDOWN.snap

The snapshot path is a local cache of the booted harness (created when missing, never
committed). Research: `docs/research/organ-keydown-gain.md` sections 6 and 7.
"""

from __future__ import annotations

import argparse
import struct
import sys
from collections.abc import Iterable
from pathlib import Path

import organ_b3_pass as ob

MODELS = (0, 5)  # B3, B3 Bass
REGISTRATIONS = ("000000000", "800000000", "080000000")
RECORDS = 4
ITEM_HIGH_KEY = 0x10
HIGH_KEYS = (0, 62)
# generator weights and the two processor windows, plus the `G` word
WEIGHTS = range(0x95122, 0x952A0)
G_WORD = 0xB44C9


def weight_words(messages: Iterable[tuple[str, int, int]]) -> dict[int, float]:
    """Last value of every PNO weight word among `(chip, dm_word, bits)` messages."""
    out = {}
    for chip, address, bits in messages:
        if chip == "PNO" and (address in WEIGHTS or address == G_WORD):
            out[address] = struct.unpack("<f", struct.pack("<I", bits))[0]
    return out


def changed(base: dict[int, float], other: dict[int, float]) -> list[int]:
    """Addresses whose value differs, a missing word included."""
    return sorted(a for a in set(base) | set(other) if base.get(a) != other.get(a))


def record_row(model: int, record: int, registration: str, words: list[int]) -> str:
    return f"model {model} record {record} drawbars {registration}: {len(words)} words change"


def item_row(index: int, high_key: int, words: list[int]) -> str:
    where = " ".join(f"{a:#x}" for a in words)
    return f"item {index} high key {high_key}: {len(words)} words change {where}".rstrip()


class Harness:  # pragma: no cover - needs the firmware
    """The booted ARM with one organ model, restored before every note."""

    def __init__(self, code: Path, sram: Path, cache: Path, model: int, key: int) -> None:
        import arm_zone_capture as zc
        from unicorn import UC_HOOK_CODE
        from unicorn.arm_const import UC_ARM_REG_R0

        self.zc, self.model, self.key = zc, model, key
        self.setup = zc.prepare(code, sram, cache)
        self.setup.keep({0})
        zc.install_organ_model(self.setup, model)
        self.setup.freeze()
        self.start = self.setup.blob
        self.emu = self.setup.emu
        self.items: list[int] = []

        def on_item(uc, _address, _size, _user) -> None:
            item = uc.reg_read(UC_ARM_REG_R0)
            if item not in self.items:
                self.items.append(item)

        self.emu.uc.hook_add(UC_HOOK_CODE, on_item, begin=ob.ITEM_KEYDOWN, end=ob.ITEM_KEYDOWN)

    def restore(self) -> None:
        self.setup.blob = self.start
        self.setup.reset()

    def note(self) -> dict[int, float]:
        """Weight words of the note-on, from the state as it is now."""
        self.setup.freeze()
        _rows, on, _off = self.zc.key_run(self.setup, "organ", self.model, self.key, 100, 8, 8)
        return weight_words((m.chip, m.dm_word, m.word2) for _t, m in on)

    def set_drawbars(self, record: int, registration: str) -> None:
        import arm_steady as ast

        rec = self.emu.read32(ob.RECORD_TABLE + 4 * record)
        for k, v in enumerate(registration):
            self.emu.write32(rec + ob.DRAWBAR_WORDS + 4 * k, int(v))
        self.emu.uc.mem_write(rec + ob.DIRTY, b"\x01")
        self.emu.uc.mem_write(rec + ob.BUSY, b"\x01")
        ast.call_preserving(self.emu, ob.RECORD_UPDATE, rec, max_insns=20_000_000)


def run(code: Path, sram: Path, cache: Path, key: int) -> list[str]:  # pragma: no cover
    lines = []
    for model in MODELS:
        h = Harness(code, sram, cache, model, key)
        h.restore()
        base = h.note()
        items = list(h.items)
        lines.append(f"model {model} key {key}: {len(items)} items, {len(base)} words")
        for record in range(RECORDS):
            for registration in REGISTRATIONS:
                h.restore()
                h.set_drawbars(record, registration)
                lines.append(record_row(model, record, registration, changed(base, h.note())))
        for index, item in enumerate(items):
            for high_key in HIGH_KEYS:
                h.restore()
                h.emu.write32(item + ITEM_HIGH_KEY, high_key)
                lines.append(item_row(index, high_key, changed(base, h.note())))
    return lines


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("code", type=Path)
    p.add_argument("sram", type=Path)
    p.add_argument("cache", type=Path)
    p.add_argument("--key", type=int, default=36)
    return p


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    a = build_parser().parse_args(argv)
    print("\n".join(run(a.code, a.sram, a.cache, a.key)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
