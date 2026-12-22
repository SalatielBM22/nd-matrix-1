#!/usr/bin/env python3
"""Effect enable gating of the booted firmware, and the type ids swept with the effects enabled.

An `Edt_Effects_k*Enable` edit does not send a DSP message by itself. It sets a flag on one stage
*task* of the unit's *pump* object; the firmware's own pump (`0xC021EEA0`, called from the timer
callback `0xC022D96C`) then writes the stage record (routine pointer, state, link, gain) into the
FX chain. The pump needs a free *write slot* per DSP channel and the pools are empty in this boot
(`docs/research/lle-fx-stage-install.md`), so `--fill` puts 5 free slots in the unit's pump, as the
opt-in LLE host `nord_lle::fx_install_at` does.

    uv run --with unicorn python -I tools/fx_enable.py target/fw_unpacked/bank0_CODE.bin \\
        target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --gate gate.csv
    uv run --with unicorn python -I tools/fx_enable.py ... --sweep sweep.csv

Evidence: `docs/research/fx-enable-gating.md` s1. Output is addresses and words only (D20).
"""

from __future__ import annotations

import argparse
import csv
import sys
from dataclasses import dataclass
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import arm_edit_capture as cap
import fx_clients as fc

# VERIFIED (disassembly of 0xC010E774 / 0xC021EB80 / 0xC021EEA0, `fx-enable-gating.md` s1):
UNIT_PUMP_OFFSET = 0xE8  # unit -> pump object
UNIT_ENABLE_BYTE = 0xFC  # unit -> current effective Fx1 enable
PUMP_TASK_LAST = 0x0C  # pump -> index of the last task (tasks = last + 1)
PUMP_TASKS = 0x10  # pump -> task pointers
PUMP_CHANNELS = 0xC8  # pump -> {count, container...}
TASK_ENABLED, TASK_STATE, TASK_FLAGS, TASK_LANE = 0x10, 0x14, 0x18, 0x24
CONTAINER_COUNT, CONTAINER_ITEMS = 0x14, 0x18
# VERIFIED (run, `lle-fx-stage-install.md` round 14 and 18): first slot kind of the stage rows of
# FX core 1, FX core 2 and the PNO core 1 chain (row table `0xC0547668`).
KIND_CORE1, KIND_CORE2, KIND_PNO1 = 0x23, 0x00, 0x46
# ASSUMED: guest address of the fabricated slot objects and their size (as `fx_install_at.rs`).
SLOT_BASE, SLOT_SIZE, SLOTS_PER_CONTAINER = 0x93000000, 0x40, 5
# VERIFIED (run): DM word windows of the stage records, FX cores and PNO core 1.
STAGE_WINDOWS = ((0xB62C0, 0xB6520), (0xC2E00, 0xC3100))
# EMPIRICAL (run): every routine pointer posted is in this pc range.
CODE_LO, CODE_HI = 0x120000, 0x128000
# VERIFIED (arm-edit-params.csv): enable id of every effect.
ENABLE_IDS = (
    "Edt_Effects_kFx1Enable",
    "Edt_Effects_kFx2Enable",
    "Edt_Effects_kAmpEnable",
    "Edt_Effects_kCmpEnable",
    "Edt_Effects_kDlyEnable",
    "Edt_Effects_kRvbEnable",
    "Edt_OrgCom_kEffectsLeslieEnable",
)
GLOBAL_ID = "Edt_Com_kFxEnable"
# Slot name, type id, enable id, extra ids dispatched while the slot is enabled.
SWEEP_SLOTS = (
    ("Fx1", "Edt_Effects_kFx1Type", "Edt_Effects_kFx1Enable", ()),
    ("Fx2", "Edt_Effects_kFx2Type", "Edt_Effects_kFx2Enable", ()),
    (
        "Dly",
        "Edt_Effects_kDlyFbFxType",
        "Edt_Effects_kDlyEnable",
        ("Edt_Effects_kDlyRateClkDiv", "Edt_Effects_kDlyMix"),
    ),
    ("Rvb", "Edt_Effects_kRvbType", "Edt_Effects_kRvbEnable", ("Edt_Effects_kRvbAmt",)),
    ("Amp", "Edt_Effects_kAmpTypeNew", "Edt_Effects_kAmpEnable", ()),
    ("Cmp", None, "Edt_Effects_kCmpEnable", ()),
)


@dataclass(frozen=True)
class Task:
    """One stage task of a pump."""

    index: int
    enabled: int
    state: int
    flags: int
    lane: int
    module_vtable: int


def read_byte(emu, address: int) -> int:
    return (emu.read32(address & ~3) >> (8 * (address & 3))) & 0xFF


def pump_tasks(emu, pump: int) -> list[Task]:
    out = []
    for i in range(emu.read32(pump + PUMP_TASK_LAST) + 1):
        t = emu.read32(pump + PUMP_TASKS + 4 * i)
        if not t:
            continue
        module = emu.read32(t)
        out.append(
            Task(
                i,
                read_byte(emu, t + TASK_ENABLED),
                emu.read32(t + TASK_STATE),
                emu.read32(t + TASK_FLAGS),
                emu.read32(t + TASK_LANE),
                emu.read32(module) if module else 0,
            )
        )
    return out


def changed_tasks(before: list[Task], after: list[Task]) -> list[Task]:
    """Tasks of `after` whose enabled byte, state or flags differ from `before`."""
    old = {t.index: (t.enabled, t.state, t.flags) for t in before}
    return [t for t in after if (t.enabled, t.state, t.flags) != old.get(t.index)]


def slot_kind(unit_index: int, container: int) -> int:
    """First stage row kind of a unit's pump container. Container 0 writes FX core 1 and container 1
    FX core 2, as in `nord_lle::fx_install_at` (VERIFIED kinds there). ASSUMED: the organ units 3
    and 9 take the PNO chain rows in both."""
    if unit_index in (3, 9):
        return KIND_PNO1
    return KIND_CORE2 if container else KIND_CORE1


def fill_slots(emu, pump: int, unit_index: int, base: int = SLOT_BASE) -> int:
    """Put five free write slots in every empty container of `pump`; returns how many.
    Containers that already hold items are left alone."""
    channels = emu.read32(pump + PUMP_CHANNELS)
    added, address = 0, base
    for j in range(min(emu.read32(channels), 2)):
        container = emu.read32(channels + 4 + 4 * j)
        if not container or emu.read32(container + CONTAINER_COUNT):
            continue
        for k in range(SLOTS_PER_CONTAINER):
            for w in range(0, SLOT_SIZE, 4):
                emu.write32(address + w, 0)
            emu.write32(address, slot_kind(unit_index, j) + k)
            emu.write32(address + 0x10, 0x00010000)  # byte +0x12 = 1: free
            emu.write32(container + CONTAINER_ITEMS + 4 * k, address)
            address += SLOT_SIZE
            added += 1
        emu.write32(container + CONTAINER_COUNT, SLOTS_PER_CONTAINER)
    return added


def stage_writes(messages) -> list[tuple[int, int, int]]:
    """`(core, dm_word, word)` of the messages inside the stage record windows."""
    return [
        (m.core, m.dm_word, m.word2)
        for m in messages
        if any(lo <= m.dm_word < hi for lo, hi in STAGE_WINDOWS)
    ]


def routine_writes(writes: list[tuple[int, int, int]]) -> list[tuple[int, int, int]]:
    """The stage writes whose word is a routine pointer."""
    return [w for w in writes if CODE_LO <= w[2] < CODE_HI]


def context_keys(messages) -> set[tuple[int, int]]:
    """`(core, dm_word)` of the messages outside the stage windows."""
    return {
        (m.core, m.dm_word)
        for m in messages
        if not any(lo <= m.dm_word < hi for lo, hi in STAGE_WINDOWS)
    }


def hex_list(writes) -> str:
    return " ".join(f"{c}:{dm:#x}={w:#x}" for c, dm, w in writes)


class Rig:  # pragma: no cover - needs the booted firmware
    def __init__(self, code: Path, sram: Path, cache: Path | None, params: Path):
        import arm_steady as ast

        self.ast = ast
        self.emu, self.blob = fc.fx_snapshot(code, sram, cache)
        self.params = {p.name: p for p in cap.load_params(params, ".")}
        markers = {n: self.params[n].edit_id for n in fc.KIND_MARKERS}
        self.units = {u.index: u for u in fc.find_units(self.emu, markers)}
        if not any(b <= SLOT_BASE <= e for b, e, _ in self.emu.uc.mem_regions()):
            self.emu.uc.mem_map(SLOT_BASE, 0x10000)
        self.noise = cap.baseline_keys(self.emu, 4, 2_000_000)

    def reset(self, unit: int, fill: bool) -> tuple[int, int]:
        self.ast.restore(self.emu, self.blob)
        self.emu.install_dsp_ports()
        address = self.units[unit].address
        pump = self.emu.read32(address + UNIT_PUMP_OFFSET)
        if fill:
            fill_slots(self.emu, pump, unit)
        return address, pump

    def has(self, address: int, name: str) -> bool:
        p = self.params.get(name)
        return p is not None and cap.value_cell(self.emu, address, p.edit_id) is not None

    def set(self, address: int, name: str, value: int, window: int = 2_000_000) -> list:
        p = self.params[name]
        during, later, error = cap.apply_value(
            self.emu, address, p.edit_id, fc.cell_word(p, value), window
        )
        if error:
            raise RuntimeError(f"{name}={value}: {error}")
        return [m for m in during + later if (m.chip, m.core, m.path, m.dm_word) not in self.noise]


GATE_FIELDS = "unit,kind,id,case,tasks,stage_writes".split(",")


def gate_rows(rig: Rig, units: list[int]) -> list[dict]:  # pragma: no cover - firmware
    """For every enable id: flagged task(s) without slots; global master off; install with slots;
    live disable (stage writes of the fade and the removal)."""
    rows = []
    for u in units:
        for name in ENABLE_IDS:
            address, pump = rig.reset(u, False)
            if not rig.has(address, name):
                continue
            kind = rig.units[u].kind
            for case in ("on", "global_off", "installed", "disabled_live"):
                address, pump = rig.reset(u, case in ("installed", "disabled_live"))
                before = pump_tasks(rig.emu, pump)
                if case == "global_off":
                    rig.set(address, GLOBAL_ID, 0)
                msgs = rig.set(address, name, 1)
                if case == "disabled_live":
                    before = pump_tasks(rig.emu, pump)
                    # 0x120 timer ticks of fade before the pump removes the stage
                    msgs = rig.set(address, name, 0, 80_000_000)
                changed = changed_tasks(before, pump_tasks(rig.emu, pump))
                rows.append(
                    {
                        "unit": u,
                        "kind": kind,
                        "id": name,
                        "case": case,
                        "tasks": " ".join(
                            f"{t.index}:{t.module_vtable:#x}:s{t.state}f{t.flags}" for t in changed
                        ),
                        "stage_writes": hex_list(stage_writes(msgs)),
                    }
                )
            print(f"unit {u} {name}", flush=True)
    return rows


TYPE6_TABLE = Path("docs/research/data/fx-reverb-type6-words-derived.csv")


def compare_words(got: dict[int, int], want: dict[int, int]) -> tuple[int, int]:
    """`(equal, total)` of the words of `want` present and equal in `got`."""
    return sum(got.get(a) == w for a, w in want.items()), len(want)


def type6_check(rig: Rig, unit: int = 0) -> tuple[int, int]:  # pragma: no cover - firmware
    """The ARM's `kRvbType` 6 words with the reverb installed against the derived table."""
    address, _ = rig.reset(unit, True)
    msgs = rig.set(address, "Edt_Effects_kRvbType", 6) + rig.set(
        address, "Edt_Effects_kRvbEnable", 1
    )
    with TYPE6_TABLE.open(newline="") as fh:
        want = {int(r["dm_word"], 16): int(r["word"], 16) for r in csv.DictReader(fh)}
    return compare_words({m.dm_word: m.word2 for m in msgs}, want)


SWEEP_FIELDS = "unit,kind,slot,type,tasks,routines,stage_writes,enabled_only_words".split(",")


def sweep_rows(rig: Rig, units: list[int], slots: set[str]) -> list[dict]:  # pragma: no cover
    """Each type of each slot with the effect enabled: stage routines posted, and the context words
    the type (and extra ids) write only when the effect is installed."""
    rows = []
    for u in units:
        for slot, type_id, enable_id, extra in SWEEP_SLOTS:
            if slot not in slots:
                continue
            address, _ = rig.reset(u, False)
            if not rig.has(address, enable_id):
                continue
            types: list[int | None] = [None]
            if type_id:
                p = rig.params[type_id]
                types = list(range(p.minimum, p.maximum + 1))
            for t in types:
                keys = {}
                for enabled in (False, True):
                    address, pump = rig.reset(u, enabled)
                    msgs = []
                    if t is not None:
                        msgs += rig.set(address, type_id, t)
                    if enabled:
                        msgs += rig.set(address, enable_id, 1)
                    for name in extra:
                        if rig.has(address, name):
                            p = rig.params[name]
                            msgs += rig.set(address, name, (p.minimum + p.maximum) // 2)
                    keys[enabled] = context_keys(msgs)
                    if enabled:
                        writes = stage_writes(msgs)
                        tasks = [x for x in pump_tasks(rig.emu, pump) if x.state or x.flags]
                        rows.append(
                            {
                                "unit": u,
                                "kind": rig.units[u].kind,
                                "slot": slot,
                                "type": "" if t is None else t,
                                "tasks": " ".join(f"{x.index}:s{x.state}f{x.flags}" for x in tasks),
                                "routines": " ".join(
                                    f"{c}:{dm:#x}={w:#x}" for c, dm, w in routine_writes(writes)
                                ),
                                "stage_writes": len(writes),
                            }
                        )
                rows[-1]["enabled_only_words"] = " ".join(
                    f"{c}:{dm:#x}" for c, dm in sorted(keys[True] - keys[False])
                )
            print(f"unit {u} {slot}", flush=True)
    return rows


def write_rows(path: Path, fields: list[str], rows: list[dict]) -> None:
    with path.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=fields, lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--params", type=Path, default=Path("docs/research/arm-edit-params.csv"))
    ap.add_argument("--units", default="0,3,4", help="unit indices (synth, organ, piano)")
    ap.add_argument("--slot", default=",".join(s[0] for s in SWEEP_SLOTS))
    ap.add_argument("--gate", type=Path, help="write the gating table")
    ap.add_argument("--sweep", type=Path, help="write the enabled type sweep")
    ap.add_argument("--type6", action="store_true", help="check the Stage reverb words")
    ns = ap.parse_args(argv)
    units = [int(x) for x in ns.units.split(",")]
    rig = Rig(ns.image, ns.sram, ns.cache, ns.params)
    if ns.type6:
        print("type 6 words equal %d of %d" % type6_check(rig))
    if ns.gate:
        write_rows(ns.gate, GATE_FIELDS, gate_rows(rig, units))
    if ns.sweep:
        write_rows(ns.sweep, SWEEP_FIELDS, sweep_rows(rig, units, set(ns.slot.split(","))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
