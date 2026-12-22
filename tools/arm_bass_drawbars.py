#!/usr/bin/env python3
"""Where the two B3 Bass items take their 16' and 8' drawbar levels (OQ90).

The real note-on of the Bass model (method `0xC00BACE8`) calls two items of an object of its own.
That object keeps itself at `+0x38` and an update routine at `+0x3C`, as the four organ records do
with their record update. The update reads the drawbar positions of the object and writes the
level array of each item. This probe finds the object on a real note-on, then:

1. edits `Db1` and `Db2` through the firmware's own edit dispatch and reads the positions;
2. runs the update for all 81 pairs of positions and reports what each level depends on;
3. sets one level at a time and lists the weight words that note-on changes;
4. plays the same key after the edits and the update, against the `8/8` registration.

    uv run --with unicorn --with capstone python tools/arm_bass_drawbars.py \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin KEYDOWN.snap

The addresses are OS v1.66. The snapshot path is a local cache of the booted harness (created
when missing, never committed). Research: `docs/research/organ-keydown-gain.md` section 7.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

import arm_bass_real_path as rp

# VERIFIED (run, code hook on a note-on; `docs/research/organ-keydown-gain.md` section 7): the
# Bass note-on method, and the update routine stored in the object the method runs on.
NOTE_METHOD, BASS_UPDATE = 0xC00BACE8, 0xC00BDC2C
SELF_WORD, CALLBACK_WORD = 0x38, 0x3C
# VERIFIED (listing and run): the three drawbar positions the update reads, its two flags, the
# two items of the object, and the level array of an item.
POSITION_WORDS = (0x40, 0x44, 0x48)
DIRTY, BUSY = 0x50, 0x51
ITEM_WORDS = (0x28, 0x2C)
LEVEL_COUNT, LEVEL_ARRAY = 0x14, 0x18
# `Edt_Org_Preset_kDb1` / `kDb2`, values in Q16.16 (`arm_edit_capture.cell_word`)
EDITS = {"Db1": 0x16D, "Db2": 0x16E}
# the other preset ids around them: vibrato, percussion, `Db3..Db9` and what follows
OTHER_IDS = (0x16B, 0x16C, *range(0x16F, 0x17A))
IDLE_TICKS = 100
POSITIONS = range(9)
PROBE_LEVEL = 127

Table = dict[tuple[int, int], list[int]]


def dependencies(table: Table) -> list[str]:
    """What each level of `table[(sixteen, eight)]` depends on: `16'`, `8'`, both or `-`."""
    pairs = sorted(table)
    out = []
    for i in range(len(table[pairs[0]])):
        names = []
        for axis, name in ((0, "16'"), (1, "8'")):
            seen: dict[int, set[int]] = {}
            for pair in pairs:
                seen.setdefault(pair[1 - axis], set()).add(table[pair][i])
            if any(len(values) > 1 for values in seen.values()):
                names.append(name)
        out.append("+".join(names) or "-")
    return out


def additive_error(table: Table) -> list[int]:
    """Largest `|L(a,b) - L(a,0) - L(0,b) + L(0,0)|` per level: 0 or 1 is a sum of two parts."""
    return [
        max(
            abs(table[a, b][i] - table[a, 0][i] - table[0, b][i] + table[0, 0][i]) for a, b in table
        )
        for i in range(len(table[0, 0]))
    ]


def level_row(pair: tuple[int, int], levels: list[list[int]]) -> str:
    return f"16' {pair[0]} 8' {pair[1]}: " + " / ".join(str(item) for item in levels)


def entry_row(item: int, entry: int, words: list[int]) -> str:
    where = " ".join(f"{a:#x}" for a in words)
    return f"item {item} entry {entry}: {len(words)} words {where}".rstrip()


def edit_row(sixteen: int, eight: int, positions: list[int], words: list[int]) -> str:
    where = " ".join(f"{a:#x}" for a in words)
    return (
        f"edit Db1={sixteen} Db2={eight}: positions {positions}, "
        f"{len(words)} words differ from 8/8 {where}".rstrip()
    )


def writing_ids(positions: dict[int, list[list[int]]]) -> list[int]:
    """Edit ids whose two edited values leave different positions, i.e. that write one."""
    return [edit_id for edit_id, seen in positions.items() if seen[0] != seen[1]]


class Bass:  # pragma: no cover - needs the firmware
    """The booted ARM with the Bass model on layer A, its object found by a real note-on."""

    def __init__(self, code: Path, sram: Path, cache: Path, key: int) -> None:
        import arm_edit_capture as aec
        from unicorn import UC_HOOK_CODE
        from unicorn.arm_const import UC_ARM_REG_R0

        self.h = rp.Harness(code, sram, cache, 5, key)
        self.emu = self.h.emu
        found: list[int] = []

        def on_method(uc, _address, _size, _user) -> None:
            found.append(uc.reg_read(UC_ARM_REG_R0))

        hook = self.emu.uc.hook_add(UC_HOOK_CODE, on_method, begin=NOTE_METHOD, end=NOTE_METHOD)
        self.h.note()
        self.emu.uc.hook_del(hook)
        self.h.restore()
        if not found:
            raise RuntimeError("the note-on did not reach the Bass method")
        self.obj = found[0]
        stores = aec.first_store_per_layer(aec.find_stores(self.emu))
        self.store = next(s for s in stores if s.kind == "organ").address

    def callback(self) -> tuple[int, int]:
        return tuple(self.emu.read32(self.obj + o) for o in (SELF_WORD, CALLBACK_WORD))  # type: ignore[return-value]

    def positions(self) -> list[int]:
        return [self.emu.read32(self.obj + o) for o in POSITION_WORDS]

    def flags(self) -> list[int]:
        return [self.emu.uc.mem_read(self.obj + o, 1)[0] for o in (DIRTY, BUSY)]

    def arrays(self) -> list[tuple[int, int]]:
        """`(address, count)` of the level array of each item."""
        items = [self.emu.read32(self.obj + o) for o in ITEM_WORDS]
        return [(self.emu.read32(i + LEVEL_ARRAY), self.emu.read32(i + LEVEL_COUNT)) for i in items]

    def levels(self) -> list[list[int]]:
        return [[self.emu.read32(a + 4 * k) for k in range(n)] for a, n in self.arrays()]

    def set_levels(self, on: tuple[int, int] | None) -> None:
        """Every level 0, except `on = (item, entry)` at `PROBE_LEVEL`."""
        for item, (address, count) in enumerate(self.arrays()):
            for k in range(count):
                self.emu.write32(address + 4 * k, PROBE_LEVEL if on == (item, k) else 0)

    def update(self) -> None:
        import arm_steady as ast

        self.emu.uc.mem_write(self.obj + DIRTY, b"\x01")
        self.emu.uc.mem_write(self.obj + BUSY, b"\x01")
        ast.call_preserving(self.emu, BASS_UPDATE, self.obj, max_insns=20_000_000)

    def set_positions(self, sixteen: int, eight: int) -> None:
        """What the two edits write (step 1 shows which word each edit reaches)."""
        for offset, value in zip(POSITION_WORDS, (sixteen, eight, eight), strict=True):
            self.emu.write32(self.obj + offset, value)

    def edit(self, edit_id: int, value: int) -> None:
        import arm_edit_capture as aec

        _during, _later, error = aec.apply_value(
            self.emu, self.store, edit_id, value << 16, window=400_000
        )
        if error:
            raise RuntimeError(f"edit {edit_id:#x}={value}: {error}")


def run(code: Path, sram: Path, cache: Path, key: int) -> list[str]:  # pragma: no cover
    b = Bass(code, sram, cache, key)
    self_word, callback = b.callback()
    lines = [
        f"object {b.obj:#x}: self {self_word:#x}, update {callback:#x}",
        f"before the update: positions {b.positions()}, levels {b.levels()}",
    ]
    b.h.restore()
    b.h.setup.rig.tick(IDLE_TICKS)
    lines.append(f"after {IDLE_TICKS} ticks: flags {b.flags()}, levels {b.levels()}")
    for name, edit_id in EDITS.items():
        for value in (0, 3, 8):
            b.h.restore()
            b.edit(edit_id, value)
            lines.append(f"edit {name}={value}: positions {b.positions()}")
    others: dict[int, list[list[int]]] = {}
    for edit_id in OTHER_IDS:
        for value in (0, 3):
            b.h.restore()
            b.edit(edit_id, value)
            others.setdefault(edit_id, []).append(b.positions())
    wrote = [f"{edit_id:#x}" for edit_id in writing_ids(others)]
    lines.append(f"other ids {[f'{i:#x}' for i in OTHER_IDS]} that write a position: {wrote}")

    table: Table = {}
    for sixteen in POSITIONS:
        for eight in POSITIONS:
            b.h.restore()
            b.set_positions(sixteen, eight)
            b.update()
            levels = b.levels()
            table[sixteen, eight] = levels[0] + levels[1]
            if sixteen in (0, 4, 8) and eight in (0, 4, 8):
                lines.append(level_row((sixteen, eight), levels))
    lines.append(f"depends on: {dependencies(table)}")
    lines.append(f"error against a sum of the two parts: {additive_error(table)}")

    b.h.restore()
    b.set_levels(None)
    silent = b.h.note()
    for item, (_address, count) in enumerate(b.arrays()):
        for entry in range(count):
            b.h.restore()
            b.set_levels((item, entry))
            lines.append(entry_row(item, entry, rp.changed(silent, b.h.note())))

    notes = {}
    for sixteen, eight in ((8, 8), (8, 0), (0, 8), (0, 0)):
        b.h.restore()
        b.edit(EDITS["Db1"], sixteen)
        b.edit(EDITS["Db2"], eight)
        positions = b.positions()
        b.update()
        notes[sixteen, eight] = b.h.note()
        words = rp.changed(notes[8, 8], notes[sixteen, eight])
        lines.append(edit_row(sixteen, eight, positions, words))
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
