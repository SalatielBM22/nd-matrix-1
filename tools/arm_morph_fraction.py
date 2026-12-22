#!/usr/bin/env python3
"""How each morph target's setter treats the fraction of a morphed value (`ns4-mrph`).

A morph dispatches `base + depth * w` as Q16.16, usually with a fraction. For one program, store and
edit id this sends the controller values that give a chosen fraction, records the DSP words, then
dispatches the whole steps on both sides (`arm_edit_capture.apply_value`, controller at rest) and
classifies the morphed words:

* `floor` / `ceil`: equal to the words of that whole step (`ceil` for a fraction of 0.5 and more is
  rounding to nearest);
* `step-1`: equal to the words of `floor - 1`;
* `continuous`: unlike every whole step;
* `no-words`: the id sends nothing in this program.

    uv run --with unicorn python tools/arm_morph_fraction.py target/fw_unpacked/bank0_CODE.bin \
        target/fw_unpacked/bank0_SRAM.bin --eeprom target/oled/eeprom.bin \
        --ns4b ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" \
        --case "Program/Bank A/Horizon Whl.ns4p|fx0|Edt_Effects_kDlyMix|wheel" --csv out.csv

Findings: `docs/research/morph-census.md`. Only derived numbers are printed.
"""

from __future__ import annotations

import argparse
import csv
import io
import sys
import zipfile
from pathlib import Path

PARAMS_CSV = Path(__file__).resolve().parent.parent / "docs/research/arm-edit-params.csv"
# Fractions aimed at: below, at and above one half.
TARGETS = (0.25, 0.5, 0.75)
EVENT_TICKS = 10
FIELDS = ("program", "store", "id", "source", "midi", "value", "class", "words")


def dispatched(base: int, depth: int, midi: int, lo: int, hi: int) -> float:
    """The morph law of the firmware: `clamp(base + depth * w, lo, hi)` with `w = v / 128`, 1.0 at
    127 (`docs/research/morph-fw-vs-native.md` s2)."""
    weight = 1.0 if midi >= 127 else midi / 128.0
    return max(float(lo), min(float(hi), base + depth * weight))


def pick_midi(base: int, depth: int, lo: int, hi: int, targets=TARGETS) -> list[int]:  # noqa: ANN001
    """For each target fraction, the controller value whose dispatched value is strictly inside the
    range and has the nearest fraction (ties: the middle of the travel). Duplicates are dropped."""
    out: list[int] = []
    for target in targets:
        best: tuple[float, float, int] | None = None
        for midi in range(1, 127):
            x = dispatched(base, depth, midi, lo, hi)
            frac = x - int(x // 1)
            if not lo < x < hi or frac == 0.0:
                continue
            key = (abs(frac - target), abs(midi - 64), midi)
            if best is None or key < best:
                best = key
        if best and best[2] not in out:
            out.append(best[2])
    return out


def classify(morphed: dict, whole: dict[int, dict], floor: int) -> str:
    """Class of the `morphed` words against the words of the whole steps `{step: words}`.

    Only the addresses that differ between some whole step and another, or that the morphed run
    wrote differently from all of them, are compared (an address every run writes alike says
    nothing about the value)."""
    runs = [morphed, *whole.values()]
    keys = {k for run in runs for k in run}
    varying = {k for k in keys if len({run.get(k) for run in runs}) > 1}
    if not keys:
        return "no-words"
    if not varying:
        return "no-change"

    def view(words: dict) -> dict:
        return {k: words.get(k) for k in varying}

    seen = view(morphed)
    matches = [step for step, words in whole.items() if view(words) == seen]
    if not matches:
        return "continuous"
    if floor in matches and floor + 1 in matches:
        return "either"
    if floor in matches:
        return "floor"
    if floor + 1 in matches:
        return "ceil"
    return f"step{matches[0] - floor:+d}"


def parse_case(text: str) -> tuple[str, str, str, str]:
    """`"member|store|id name|source"`."""
    parts = text.split("|")
    if len(parts) != 4 or parts[3] not in ("wheel", "at", "pedal"):
        raise ValueError(f"bad case {text!r}, want MEMBER|STORE|ID|wheel, at or pedal")
    return parts[0], parts[1], parts[2], parts[3]


def rows_csv(rows: list[tuple]) -> str:
    buf = io.StringIO()
    writer = csv.writer(buf, lineterminator="\n")
    writer.writerow(FIELDS)
    writer.writerows(rows)
    return buf.getvalue()


def run_program(ctx: dict, member: str, cases: list) -> list[tuple]:  # pragma: no cover - firmware
    """Boot `member` once and classify every `(store, id, source)` case of it."""
    import arm_edit_capture as aec
    import arm_keydown as kd
    import arm_morph_census as mc
    import arm_program_load as pg
    import arm_program_morph as am
    import arm_screens as sc
    import arm_steady as ast

    with zipfile.ZipFile(ctx["ns4b"]) as archive:
        program = archive.read(member)
    session = sc.Session(Path(ctx["image"]), Path(ctx["sram"]))
    emu = session.emu
    kd.install_board_present(emu)
    session.load_eeproms(pg.build_image(Path(ctx["eeprom"]).read_bytes(), program, "fraction"))
    session.boot()
    session.run(30)
    emu.install_dsp_ports()
    rig = kd.Rig(emu, kd.Uart2().install(emu))
    rig.tick(20)
    if not any(b <= aec.SCRATCH <= e for b, e, _ in emu.uc.mem_regions()):
        emu.uc.mem_map(aec.SCRATCH, 0x1000)
    blob = ast.snapshot(emu)
    names = am.id_names(PARAMS_CSV)
    by_name = {v: k for k, v in names.items()}
    with PARAMS_CSV.open(encoding="utf-8") as fh:
        ranges = {r["name"]: (int(r["min"]), int(r["max"])) for r in csv.DictReader(fh)}
    stores = mc.all_stores(emu)

    def restore() -> None:
        ast.restore(emu, blob)
        emu.install_dsp_ports()
        ast.enable_real_timer(emu)

    def words(messages) -> dict:  # noqa: ANN001
        return {(m.chip, m.core, m.path, m.word1): m.word2 for m in messages}

    out: list[tuple] = []
    for store, name, source in cases:
        address = stores[store]
        eid = by_name[name]
        cell = aec.value_cell(emu, address, eid)
        restore()
        base, depths = am.cell_rows([emu.read32(cell + 4 * k) for k in range(4)])
        depth = depths[am.CELL_SOURCES.index(source)]
        lo, hi = ranges[name]
        idle: list = []
        restore()
        for _ in (0, 1):
            idle += [m for _t, m in rig.tick(EVENT_TICKS)]
        noise = {(m.chip, m.core, m.path, m.word1) for m in idle}
        whole: dict[int, dict] = {}
        for midi in pick_midi(base, depth, lo, hi):
            x = dispatched(base, depth, midi, lo, hi)
            floor = int(x // 1)
            restore()
            rig.send(am.event_bytes(source, midi))
            morphed = words(m for _t, m in rig.tick(EVENT_TICKS))
            morphed = {k: v for k, v in morphed.items() if k not in noise}
            for step in (floor - 1, floor, floor + 1):
                if step in whole or not lo <= step <= hi:
                    continue
                restore()
                during, later, _err = aec.apply_value(
                    emu, address, eid, step << 16, window=EVENT_TICKS * 200_000
                )
                got = words(during + later)
                whole[step] = {k: v for k, v in got.items() if k not in noise}
            near = {s: whole[s] for s in (floor - 1, floor, floor + 1) if s in whole}
            out.append(
                (member, store, name, source, midi, f"{x:.4f}", classify(morphed, near, floor),
                 len(morphed))
            )  # fmt: skip
    return out


def _worker(job: tuple) -> list[tuple]:  # pragma: no cover - firmware
    ctx, member, cases = job
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    try:
        return run_program(ctx, member, cases)
    except Exception as exc:  # noqa: BLE001 - one program must not stop the rest
        return [(member, c[0], c[1], c[2], "", "", f"error {type(exc).__name__}: {exc}", "")
                for c in cases]  # fmt: skip


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the local firmware
    import multiprocessing as mp

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--eeprom", type=Path, required=True)
    ap.add_argument("--ns4b", type=Path, required=True)
    ap.add_argument("--case", action="append", required=True)
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--csv", type=Path)
    ns = ap.parse_args(argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    grouped: dict[str, list] = {}
    for text in ns.case:
        member, store, name, source = parse_case(text)
        grouped.setdefault(member, []).append((store, name, source))
    ctx = {k: str(getattr(ns, k)) for k in ("image", "sram", "eeprom", "ns4b")}
    with mp.get_context("spawn").Pool(ns.jobs, maxtasksperchild=1) as pool:
        results = pool.map(_worker, [(ctx, m, c) for m, c in grouped.items()])
    rows = [row for group in results for row in group]
    text = rows_csv(rows)
    if ns.csv:
        ns.csv.write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
