#!/usr/bin/env python3
"""Every morph depth the firmware loads and moves, for every factory program (`ns4-mrph`).

For each `.ns4p` the program goes into the Store record of the EEPROM image
(`arm_program_load.build_image`), the firmware boots and recalls it, and two things are read:

* **cells**: the value cells `[base, wheel, aftertouch, pedal]` of every morph-capable edit id in
  every edit store (the stores are found in the heap by their class pointer, so the FX chains and
  the common store are included, not only the layer stores);
* **moves**: with each of Mod Wheel, Aftertouch and Control Pedal at 127 on its own, the values the
  layer client dispatch `0xC00CC4F0` receives (what the firmware actually moves).

No file layout of this repository is involved, so the result is the firmware's own answer to
"which parameters do factory programs morph". One JSON line per program (resumable); only derived
numbers, never commit the firmware, a program file or the raw output.

    uv run --with unicorn python tools/arm_morph_census.py run target/fw_unpacked/bank0_CODE.bin \
        target/fw_unpacked/bank0_SRAM.bin --eeprom target/oled/eeprom.bin \
        --ns4b ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" \
        --out target/morph_census.jsonl --jobs 4
    python tools/arm_morph_census.py report target/morph_census.jsonl

Findings: `docs/research/morph-census.md`.
"""

from __future__ import annotations

import argparse
import json
import struct
import sys
import zipfile
from pathlib import Path

PARAMS_CSV = Path(__file__).resolve().parent.parent / "docs/research/arm-edit-params.csv"
SOURCE_NAMES = ("wheel", "at", "pedal")
# Ticks after a controller event. The values settle by tick 3 (`morph-fw-vs-native.md` s2).
EVENT_TICKS = 10
# EMPIRICAL (runs of this tool): the firmware heap that holds the edit stores.
HEAP_BASE, HEAP_END = 0x90000000, 0x91400000
# VERIFIED (run): class words of the FX chain store and the common store of the v1.66 image.
EXTRA_CLASSES = (0xC02BAD68, 0xC027A77C)
# Offset of the chain / layer number inside a store object.
STORE_NUMBER = 0x10


def find_words(blob: bytes, words: set[int], base: int = 0) -> list[tuple[int, int]]:
    """`(address, word)` of every 4-byte aligned occurrence of one of `words` in `blob`."""
    hits: list[tuple[int, int]] = []
    for word in words:
        needle = struct.pack("<I", word)
        at = blob.find(needle)
        while at >= 0:
            if at % 4 == 0:
                hits.append((base + at, word))
            at = blob.find(needle, at + 1)
    return sorted(hits)


def read_window(regions, mem_read, lo: int, hi: int) -> bytes:  # noqa: ANN001 - unicorn accessors
    """The bytes of `[lo, hi)`, unmapped gaps as zeros. `regions` are `(begin, last, perms)`."""
    out = bytearray(hi - lo)
    for begin, last, _perms in regions:
        a, b = max(begin, lo), min(last + 1, hi)
        if a < b:
            out[a - lo : b - lo] = mem_read(a, b - a)
    return bytes(out)


def depth_row(store: str, name: str, cells: tuple[int, tuple[int, int, int]]) -> list | None:
    """`[store, name, base, wheel, at, pedal]`, or None when every depth is zero."""
    base, depths = cells
    if not any(depths):
        return None
    return [store, name, base, *depths]


def program_members(names: list[str]) -> list[str]:
    """The program entries of a backup archive, sorted."""
    return sorted(n for n in names if n.startswith("Program/") and n.endswith(".ns4p"))


def done_programs(out: Path) -> set[str]:
    """Programs already written to the JSON-lines output (resume)."""
    if not out.exists():
        return set()
    done: set[str] = set()
    for line in out.read_text(encoding="utf-8").splitlines():
        try:
            done.add(json.loads(line)["program"])
        except (json.JSONDecodeError, KeyError):  # a line cut by an interrupted run
            continue
    return done


def load_rows(path: Path) -> list[dict]:
    """The records of a census file (the last record of a program wins)."""
    rows: dict[str, dict] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        try:
            rec = json.loads(line)
        except json.JSONDecodeError:
            continue
        rows[rec["program"]] = rec
    return [rows[k] for k in sorted(rows)]


def store_kind(store: str) -> str:
    """`"synth4"` to `"synth"`."""
    return store.rstrip("0123456789")


def summarise(records: list[dict]) -> list[tuple[str, str, int, int, int, int]]:
    """`(store kind, parameter, programs, wheel, at, pedal)` over the loaded cells."""
    seen: dict[tuple[str, str], list[set[str]]] = {}
    for rec in records:
        for store, name, _base, *depths in rec.get("cells", []):
            sets = seen.setdefault((store_kind(store), name), [set(), set(), set(), set()])
            sets[0].add(rec["program"])
            for i, depth in enumerate(depths):
                if depth:
                    sets[1 + i].add(rec["program"])
    return [(k, n, *(len(s) for s in sets)) for (k, n), sets in sorted(seen.items())]


def mirrored(store: str) -> bool:
    """True for a second copy of a store: `fx6..fx11` mirror `fx0..fx5` and the `ext` layers mirror
    the levels. The firmware dispatches through the first copy only (EMPIRICAL, census runs)."""
    return store_kind(store) == "ext" or (store_kind(store) == "fx" and int(store[2:]) >= 6)


def unmoved(record: dict) -> list[list]:
    """Cells with a depth whose store and id the firmware did not re-dispatch for that source.
    Mirror copies are left out."""
    moved = {(source, store, name) for source, store, name, _v in record.get("moves", [])}
    out = []
    for store, name, _base, *depths in record.get("cells", []):
        if mirrored(store):
            continue
        for source, depth in zip(SOURCE_NAMES, depths, strict=True):
            if depth and (source, store, name) not in moved:
                out.append([store, name, source, depth])
    return out


def all_stores(emu, named: tuple[int, ...] = ()) -> dict[str, int]:  # noqa: ANN001
    """`{label: address}` of the edit stores: the layer stores (`synth4`), the FX chains (`fx0`)
    and the common store. Store objects are found in the heap by their class word (the classes of
    the layer stores, `EXTRA_CLASSES` and those of the `named` addresses); a store that is not a
    layer store is named by the id it owns (delay mix: FX chain, layer level: common store)."""
    import arm_edit_capture as aec
    import arm_program_morph as am

    names = am.id_names(PARAMS_CSV)
    by_name = {v: k for k, v in names.items()}
    layer_stores = {s.address: f"{s.kind}{s.layer}" for s in aec.find_stores(emu)}
    heap = read_window(emu.uc.mem_regions(), emu.uc.mem_read, HEAP_BASE, HEAP_END)
    classes = {emu.read32(a) for a in layer_stores}
    classes |= {emu.read32(a) for a in named} | set(EXTRA_CLASSES)
    mix = by_name["Edt_Effects_kDlyMix"]
    level = by_name["Edt_SynCom_kLayerLevelSynC"]
    stores = dict(layer_stores)
    for address, _word in find_words(heap, classes, HEAP_BASE):
        if address in stores:
            continue
        if aec.value_cell(emu, address, mix) is not None:
            stores[address] = f"fx{emu.read32(address + STORE_NUMBER)}"
        elif aec.value_cell(emu, address, level) is not None:
            stores[address] = "common"
    out: dict[str, int] = {}
    for address, label in sorted(stores.items()):
        out.setdefault(label, address)  # the second store of a layer mirrors the first
    return out


def census_program(ctx: dict, member: str) -> dict:  # pragma: no cover - needs the local firmware
    """Boot with `member` stored and read its cells and moves."""
    import arm_edit_capture as aec
    import arm_keydown as kd
    import arm_program_load as pg
    import arm_program_morph as am
    import arm_screens as sc
    import arm_steady as ast
    import unicorn.arm_const as uc_arm

    with zipfile.ZipFile(ctx["ns4b"]) as archive:
        program = archive.read(member)
    session = sc.Session(Path(ctx["image"]), Path(ctx["sram"]))
    emu = session.emu
    kd.install_board_present(emu)
    session.load_eeproms(pg.build_image(Path(ctx["eeprom"]).read_bytes(), program, "census"))
    session.boot()
    session.run(30)
    emu.install_dsp_ports()
    rig = kd.Rig(emu, kd.Uart2().install(emu))
    rig.tick(20)
    names = am.id_names(PARAMS_CSV)
    ids = am.morph_ids(PARAMS_CSV)
    log: list[tuple[int, int, int | None]] = []

    def hook(uc, _a, _s, _u) -> None:  # noqa: ANN001
        r3 = uc.reg_read(uc_arm.UC_ARM_REG_R3)
        try:
            val: int | None = int.from_bytes(uc.mem_read(r3, 4), "little")
        except Exception:  # noqa: BLE001 - unmapped pointer
            val = None
        log.append((uc.reg_read(uc_arm.UC_ARM_REG_R0), uc.reg_read(uc_arm.UC_ARM_REG_R2), val))

    emu.uc.hook_add(emu._u.UC_HOOK_CODE, hook, begin=aec.DISPATCH, end=aec.DISPATCH)
    blob = ast.snapshot(emu)
    moves_raw = []
    for source in SOURCE_NAMES:
        ast.restore(emu, blob)
        emu.install_dsp_ports()
        ast.enable_real_timer(emu)
        log.clear()
        rig.send(am.event_bytes(source, 127))
        rig.tick(EVENT_TICKS)
        for (store, eid), value in sorted(am.last_values(log).items()):
            moves_raw.append((source, store, eid, value))
    ast.restore(emu, blob)
    stores = {a: label for label, a in all_stores(emu, tuple(m[1] for m in moves_raw)).items()}
    cells = []
    for address, label in sorted(stores.items()):
        for eid in ids:
            cell = aec.value_cell(emu, address, eid)
            if cell is None:
                continue
            try:
                words = [emu.read32(cell + 4 * k) for k in range(4)]
            except Exception:  # noqa: BLE001 - a stale array pointer
                continue
            row = depth_row(label, names[eid], am.cell_rows(words))
            if row:
                cells.append(row)
    cells = sorted({tuple(c) for c in cells})
    moves = sorted(
        {
            (source, stores.get(store, hex(store)), names.get(eid, hex(eid)), value)
            for source, store, eid, value in moves_raw
        }
    )
    return {"program": member, "cells": [list(c) for c in cells], "moves": [list(m) for m in moves]}


def _worker(job: tuple[dict, str]) -> dict:  # pragma: no cover - needs the local firmware
    ctx, member = job
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    try:
        return census_program(ctx, member)
    except Exception as exc:  # noqa: BLE001 - one bad program must not stop the census
        return {"program": member, "error": f"{type(exc).__name__}: {exc}"}


def run(ns: argparse.Namespace) -> int:  # pragma: no cover - needs the local firmware
    import multiprocessing as mp

    with zipfile.ZipFile(ns.ns4b) as archive:
        members = program_members(archive.namelist())
    if ns.program:
        members = [m for m in members if m in ns.program]
    done = done_programs(ns.out)
    ctx = {k: str(getattr(ns, k)) for k in ("image", "sram", "eeprom", "ns4b")}
    jobs = [(ctx, m) for m in members if m not in done]
    print(f"{len(members)} programs, {len(done)} done, {len(jobs)} to run")
    with mp.get_context("spawn").Pool(ns.jobs, maxtasksperchild=1) as pool:
        with ns.out.open("a", encoding="utf-8") as fh:
            for i, rec in enumerate(pool.imap_unordered(_worker, jobs), 1):
                fh.write(json.dumps(rec) + "\n")
                fh.flush()
                print(f"{i}/{len(jobs)} {rec['program']} {rec.get('error', '')}", flush=True)
    return 0


def report_lines(records: list[dict]) -> list[str]:
    """Count table of a census plus the errors and the depths that never move."""
    errors = [r for r in records if "error" in r]
    lines = [f"{len(records)} programs, {len(errors)} errors"]
    morphed = sum(1 for r in records if r.get("cells"))
    lines.append(f"{morphed} programs with at least one depth")
    for kind, name, total, wheel, at, pedal in summarise(records):
        lines.append(
            f"{kind:8s} {name:34s} {total:4d}  wheel {wheel:3d} at {at:3d} pedal {pedal:3d}"
        )
    stuck: dict[tuple[str, str], set[str]] = {}
    for rec in records:
        for store, name, _source, _depth in unmoved(rec):
            stuck.setdefault((store_kind(store), name), set()).add(rec["program"])
    for (kind, name), programs in sorted(stuck.items()):
        lines.append(f"not moved: {kind} {name} in {len(programs)} programs")
    return lines


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the local firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("image", type=Path)
    r.add_argument("sram", type=Path)
    r.add_argument("--eeprom", type=Path, required=True)
    r.add_argument("--ns4b", type=Path, required=True)
    r.add_argument("--out", type=Path, required=True)
    r.add_argument("--jobs", type=int, default=4)
    r.add_argument("--program", action="append", help="archive member (default: all)")
    p = sub.add_parser("report")
    p.add_argument("census", type=Path)
    ns = ap.parse_args(argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    if ns.cmd == "run":
        return run(ns)
    print("\n".join(report_lines(load_rows(ns.census))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
