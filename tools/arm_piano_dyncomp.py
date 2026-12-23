#!/usr/bin/env python3
"""ARM oracle for piano Dyn Comp: does any word sent to a DSP depend on the setting?

`live` loads one piano sound, applies `Edt_Pno_kDynComp` through the real handler of the piano value
store and, for Dyn Comp 0 against 3 and 0 against 0 (the run-to-run noise), compares every message
sent at the edit and at piano load, select and note-on (two velocities). It also prints the ARM
program counters that read the stored field. The addresses of that field are OS v1.66 literals.

    uv run --with unicorn --with capstone python tools/arm_piano_dyncomp.py live \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \
        --cache target/keydown.snap --ns4b "<backup>.ns4b" \
        --npno "Piano/Grand/Velvet Grand Med 6.1.npno"

`logs A B` compares two `boot_log.jsonl` files of `tools/arm_bulk_tables.py capture` (program
recall). `docs/research/piano-unison.md` has the procedure and the results.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from pathlib import Path

EDIT_DYN_COMP = 0x15E
# EMPIRICAL (OS v1.66): the RAM cells that change with the setting, found by diffing RAM after the
# edit at 0 and at 3: the store word and the program copy.
STORED_FIELD = (0x9103DAB0, 0xC055B154)


def differences(a: list[tuple], b: list[tuple]) -> tuple[Counter, Counter]:
    """Messages only in `a` and only in `b`, order ignored."""
    return Counter(a) - Counter(b), Counter(b) - Counter(a)


def differing(a: list[tuple], b: list[tuple]) -> int:
    """Unmatched messages of the longer side: a changed one counts once, an extra one counts."""
    only_a, only_b = differences(a, b)
    return max(sum(only_a.values()), sum(only_b.values()))


def log_keys(path: Path) -> list[tuple]:
    """The `(chip, core, w1, w2)` of every message of a `boot_log.jsonl`."""
    rows = (json.loads(line) for line in path.read_text().splitlines() if line.strip())
    return [(r["chip"], r["core"], r["w1"], r["w2"]) for r in rows]


def summary(label: str, a: list[tuple], b: list[tuple], limit: int = 12) -> dict:
    """Counts and the first differing messages of one comparison."""
    only_a, only_b = differences(a, b)
    return {
        "case": label,
        "messages": [len(a), len(b)],
        "differing": differing(a, b),
        "only_first": [list(k) for k in sorted(only_a, key=repr)[:limit]],
        "only_second": [list(k) for k in sorted(only_b, key=repr)[:limit]],
    }


def live(ns: argparse.Namespace) -> None:  # pragma: no cover - drives the firmware
    import arm_edit_capture as ec
    import arm_keydown as kd
    import arm_piano_load as pl
    import arm_steady as ast
    import unicorn
    from unicorn.arm_const import UC_ARM_REG_PC

    rig = kd.build_rig(ns.image, ns.sram, ns.cache)
    emu = rig.emu
    library = pl.device_image(pl.read_npno(ns.ns4b, ns.npno), "Library.npno")
    pl.LibraryStub({1: library}, pl.KIND_FULL).install(emu)
    pl.load_sound(emu, pl.managers(emu)[0], 1)
    pl.select_sound(emu, 1)
    pl.install_dsp_ready(emu)
    rig.tick(2)
    store = next(s for s in ec.find_stores(emu) if s.kind == "piano")
    base = ast.snapshot(emu)
    readers: set[int] = set()

    def on_read(uc, access, address, size, value, data):
        readers.add(uc.reg_read(UC_ARM_REG_PC))

    for address in STORED_FIELD:
        emu.uc.hook_add(unicorn.UC_HOOK_MEM_READ, on_read, begin=address, end=address + 3)

    def keys(messages):
        return [(m.path, m.comm, m.word1, m.word2) for m in messages]

    def edit(value):
        ast.restore(emu, base)
        during, later, error = ec.apply_value(emu, store.address, EDIT_DYN_COMP, value, window=1000)
        if error:
            raise RuntimeError(f"edit {value}: {error}")
        return keys(during + later + [m for _, m in rig.tick(300)])

    def play(value, velocity):
        edit(value)
        rig.tick(20)
        emu.clear_messages()
        readers.clear()
        pl.load_sound(emu, pl.managers(emu)[0], 1)
        pl.select_sound(emu, 1)
        sent = list(emu.messages) + [m for _, m in rig.tick(300)]
        rig.send(kd.note_on(60, velocity))
        sent += [m for _, m in rig.tick(400)]
        return keys(sent)

    for other in (0, 3):
        print(json.dumps(summary(f"edit 0 vs {other}", edit(0), edit(other))))
    for velocity in (20, 127):
        for other in (0, 3):
            first, second = play(0, velocity), play(other, velocity)
            case = summary(f"load+note vel {velocity}, 0 vs {other}", first, second)
            # Voice slots move between runs, so compare the values alone as well.
            values = [[(k[0], k[1], k[3]) for k in s] for s in (first, second)]
            case["differing_values"] = differing(*values)
            case["readers"] = [hex(pc) for pc in sorted(readers)]
            print(json.dumps(case))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    run = sub.add_parser("live")
    run.add_argument("image", type=Path)
    run.add_argument("sram", type=Path)
    run.add_argument("--cache", type=Path)
    run.add_argument("--ns4b", type=Path, required=True)
    run.add_argument("--npno", required=True)
    logs = sub.add_parser("logs")
    logs.add_argument("first", type=Path)
    logs.add_argument("second", type=Path)
    ns = ap.parse_args(argv)
    if ns.cmd == "logs":
        print(json.dumps(summary("recall", log_keys(ns.first), log_keys(ns.second))))
    else:  # pragma: no cover - drives the firmware
        live(ns)
    return 0


if __name__ == "__main__":
    sys.exit(main())
