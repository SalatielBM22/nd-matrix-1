#!/usr/bin/env python3
"""What the native engine holds of the firmware's morph depths (`ns4-mrph`).

Joins the firmware census (`tools/arm_morph_census.py run`, JSON lines) with the depth list of the
engine after a program load (`morph_engine_census` of `nord-tools`, CSV) and counts, per parameter,
the programs where the engine holds the same depth, a different one, or none.

    cargo run --release -p nord-tools --bin morph_engine_census -- <ns4b> > target/morph_engine.csv
    python tools/arm_morph_compare.py target/morph_census.jsonl target/morph_engine.csv

Findings: `docs/research/morph-census.md`. Only derived numbers are printed.
"""

from __future__ import annotations

import argparse
import csv
import sys
from pathlib import Path

import arm_morph_census as mc

# Engine instance of a layer level (`morph_engine_census::LEVEL_NAMES`).
LEVELS = (
    "Edt_OrgCom_kLayerLevelOrgA",
    "Edt_OrgCom_kLayerLevelOrgB",
    "Edt_PnoCom_kLayerLevelPnoA",
    "Edt_PnoCom_kLayerLevelPnoB",
    "Edt_SynCom_kLayerLevelSynA",
    "Edt_SynCom_kLayerLevelSynB",
    "Edt_SynCom_kLayerLevelSynC",
)
# Engine `fx_chains` of each firmware chain store. EMPIRICAL: `fx0..fx2` are the synth chains,
# `fx3` the organ chain (the engine applies it to both organ layers), `fx4`, `fx5` the pianos;
# the counts of this tool confirm it (a wrong map shows as `differs` / `missing`).
FX_CHAINS = {0: (4,), 1: (5,), 2: (6,), 3: (0, 1), 4: (2,), 5: (3,)}
# One step of tolerance: the engine stores depths as `steps / full scale` in `f32`.
TOLERANCE = 1.0
CLASSES = ("same", "differs", "missing")


def engine_instances(store: str, name: str) -> tuple[int, ...]:
    """Engine instances that hold the depth of firmware `store`, `name`."""
    if name in LEVELS:
        return (LEVELS.index(name),)
    kind = mc.store_kind(store)
    number = int(store[len(kind) :] or 0)
    if kind == "fx":
        return FX_CHAINS[number]
    if kind == "synth":
        return (number - 4,)
    if kind == "piano":
        return (number - 2,)
    return (number,)


def load_engine(path: Path) -> dict[str, dict[tuple[str, int], tuple[float, ...]]]:
    """`{program: {(name, instance): (wheel, at, pedal)}}` of the engine CSV."""
    out: dict[str, dict[tuple[str, int], tuple[float, ...]]] = {}
    with path.open(encoding="utf-8", newline="") as fh:
        for row in csv.DictReader(fh):
            key = (row["name"], int(row["instance"]))
            depths = tuple(float(row[s]) for s in mc.SOURCE_NAMES)
            out.setdefault(row["program"], {})[key] = depths
    return out


def classify(depths: list[int], held: tuple[float, ...] | None) -> str:
    """`same`, `differs` or `missing` for one firmware cell against one engine instance."""
    if held is None:
        return "missing"
    close = all(abs(a - b) <= TOLERANCE for a, b in zip(depths, held, strict=True))
    return "same" if close else "differs"


def compare(records: list[dict], engine: dict) -> dict[str, dict[str, set[str]]]:
    """`{parameter: {class: programs}}`; a program counts once per parameter, in its worst class."""
    worst: dict[tuple[str, str], int] = {}
    for rec in records:
        program = rec.get("program", "")
        held = engine.get(program, {})
        for store, name, _base, *depths in rec.get("cells", []):
            if mc.mirrored(store):
                continue
            for instance in engine_instances(store, name):
                rank = CLASSES.index(classify(depths, held.get((name, instance))))
                key = (name, program)
                worst[key] = max(worst.get(key, 0), rank)
    out: dict[str, dict[str, set[str]]] = {}
    for (name, program), rank in worst.items():
        out.setdefault(name, {c: set() for c in CLASSES})[CLASSES[rank]].add(program)
    return out


def engine_only(records: list[dict], engine: dict) -> dict[str, set[str]]:
    """Engine depths with no firmware cell behind them, `{parameter: programs}`."""
    out: dict[str, set[str]] = {}
    for rec in records:
        if "error" in rec:
            continue
        program = rec["program"]
        known = {
            (name, instance)
            for store, name, *_ in rec.get("cells", [])
            if not mc.mirrored(store)
            for instance in engine_instances(store, name)
        }
        for name, instance in engine.get(program, {}):
            if (name, instance) not in known:
                out.setdefault(name, set()).add(program)
    return out


def table_lines(records: list[dict], engine: dict) -> list[str]:
    lines = [f"{'parameter':34s} {'programs':>8s} {'same':>5s} {'differs':>7s} {'missing':>7s}"]
    for name, classes in sorted(compare(records, engine).items()):
        total = sum(len(v) for v in classes.values())
        cells = " ".join(f"{len(classes[c]):>{max(len(c), 5)}d}" for c in CLASSES)
        lines.append(f"{name:34s} {total:8d} {cells}")
    for name, programs in sorted(engine_only(records, engine).items()):
        lines.append(f"engine only: {name} in {len(programs)} programs")
    return lines


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("census", type=Path)
    ap.add_argument("engine", type=Path)
    ns = ap.parse_args(argv)
    print("\n".join(table_lines(mc.load_rows(ns.census), load_engine(ns.engine))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
