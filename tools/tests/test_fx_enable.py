"""Unit tests for tools/fx_enable.py on a synthetic memory (no firmware)."""

from __future__ import annotations

import csv
import re
from dataclasses import dataclass
from pathlib import Path
from types import SimpleNamespace

import fx_enable as fe
import pytest

DATA = Path(__file__).resolve().parents[2] / "docs/research/data"
# VERIFIED (sweep): FX core 1 entries with no core 2 twin at `pc - 0x974` (compressor, delay
# `0x1206B0` / `0x1208AF`, multi-tap reverb `0x120FDB` / `0x1211C1`).
NO_TWIN = {0x120630, 0x1206B0, 0x1208AF, 0x120FDB, 0x1211C1}
# VERIFIED (sweep): the organ unit's routines sit this far above the FX core 1 copies.
ORGAN_SHIFT = 0x367


class Mem:
    """Word memory with the two calls `fx_enable` uses."""

    def __init__(self) -> None:
        self.words: dict[int, int] = {}

    def read32(self, address: int) -> int:
        return self.words.get(address, 0)

    def write32(self, address: int, value: int) -> None:
        self.words[address] = value & 0xFFFFFFFF


@dataclass
class Msg:
    core: int
    dm_word: int
    word2: int


PUMP, CHANNELS, C1, C2 = 0x1000, 0x2000, 0x3000, 0x4000


def make_pump() -> Mem:
    m = Mem()
    m.write32(PUMP + fe.PUMP_CHANNELS, CHANNELS)
    m.write32(CHANNELS, 2)
    m.write32(CHANNELS + 4, C1)
    m.write32(CHANNELS + 8, C2)
    return m


def kinds(m: Mem, container: int) -> list[int]:
    items = [m.read32(container + fe.CONTAINER_ITEMS + 4 * k) for k in range(5)]
    assert all(fe.read_byte(m, a + 0x12) == 1 for a in items)
    return [m.read32(a) for a in items]


def test_fill_slots_gives_each_container_the_rows_of_its_core() -> None:
    m = make_pump()
    assert fe.fill_slots(m, PUMP, 0) == 10
    assert kinds(m, C1) == [0x23, 0x24, 0x25, 0x26, 0x27]
    assert kinds(m, C2) == [0, 1, 2, 3, 4]
    assert m.read32(C1 + fe.CONTAINER_COUNT) == m.read32(C2 + fe.CONTAINER_COUNT) == 5


def test_fill_slots_gives_the_organ_unit_the_pno_rows() -> None:
    m = make_pump()
    fe.fill_slots(m, PUMP, 3)
    assert kinds(m, C1) == kinds(m, C2) == [0x46, 0x47, 0x48, 0x49, 0x4A]


def test_fill_slots_leaves_a_filled_container_alone() -> None:
    m = make_pump()
    m.write32(C1 + fe.CONTAINER_COUNT, 1)
    assert fe.fill_slots(m, PUMP, 0) == 5


def test_pump_tasks_reads_state_and_changed_tasks_reports_only_differences() -> None:
    m = make_pump()
    m.write32(PUMP + fe.PUMP_TASK_LAST, 2)
    for i, t in enumerate((0x5000, 0x5100, 0x5200)):
        m.write32(PUMP + fe.PUMP_TASKS + 4 * i, t)
        m.write32(t, 0x6000 + 4 * i)
        m.write32(0x6000 + 4 * i, 0xC02BAF7C + i)
    before = fe.pump_tasks(m, PUMP)
    assert [t.module_vtable for t in before] == [0xC02BAF7C, 0xC02BAF7D, 0xC02BAF7E]
    m.write32(0x5100 + fe.TASK_FLAGS, 1)
    after = fe.pump_tasks(m, PUMP)
    assert [(t.index, t.flags) for t in fe.changed_tasks(before, after)] == [(1, 1)]


def test_slot_kind_by_unit_and_container() -> None:
    assert fe.slot_kind(0, 0) == fe.KIND_CORE1
    assert fe.slot_kind(0, 1) == fe.KIND_CORE2
    assert fe.slot_kind(9, 1) == fe.KIND_PNO1


def test_rig_set_raises_when_the_emulation_fails(monkeypatch) -> None:
    rig = fe.Rig.__new__(fe.Rig)
    rig.emu, rig.noise = None, set()
    rig.params = {"p": SimpleNamespace(edit_id=7)}
    monkeypatch.setattr(fe.fc, "cell_word", lambda _p, v: v)
    monkeypatch.setattr(fe.cap, "apply_value", lambda *_a: ([], [], "bad fetch"))
    with pytest.raises(RuntimeError, match="p=1: bad fetch"):
        rig.set(0, "p", 1)


def test_stage_writes_routines_and_context_keys_split_the_messages() -> None:
    msgs = [Msg(2, 0xB63EE, 0x123707), Msg(2, 0xB63F2, 0x3BA3D70A), Msg(1, 0xB0168, 5)]
    writes = fe.stage_writes(msgs)
    assert writes == [(2, 0xB63EE, 0x123707), (2, 0xB63F2, 0x3BA3D70A)]
    assert fe.routine_writes(writes) == [(2, 0xB63EE, 0x123707)]
    assert fe.context_keys(msgs) == {(1, 0xB0168)}
    assert fe.hex_list(writes[:1]) == "2:0xb63ee=0x123707"


def test_enable_ids_and_sweep_slots_agree() -> None:
    assert {s[2] for s in fe.SWEEP_SLOTS} <= set(fe.ENABLE_IDS)


def rows(name: str) -> list[dict[str, str]]:
    with (DATA / name).open(newline="") as fh:
        return list(csv.DictReader(fh))


def posted(row: dict[str, str]) -> list[int]:
    return [int(m, 16) for m in re.findall(r"=(0x[0-9a-f]+)", row["routines"])]


def test_compare_words_counts_equal_and_total() -> None:
    assert fe.compare_words({1: 2, 3: 4}, {1: 2, 3: 5, 7: 8}) == (1, 3)


def test_committed_gate_table_needs_both_enables_and_every_id_but_leslie_has_a_task() -> None:
    gate = rows("fx-enable-gate.csv")
    assert {r["unit"] for r in gate} == {"0", "3", "4", "9"}
    for unit in "049":
        same = [(r["id"], r["tasks"]) for r in gate if r["unit"] == unit and r["case"] == "on"]
        assert [t.split(":")[0] for _, t in same if t] == [
            r["tasks"].split(":")[0]
            for r in gate
            if r["unit"] == "3" and r["case"] == "on" and r["tasks"]
        ]
    assert all(not r["tasks"] and not r["stage_writes"] for r in gate if r["case"] == "global_off")
    for r in gate:
        silent = r["id"] == "Edt_OrgCom_kEffectsLeslieEnable"
        if r["case"] != "global_off":
            assert bool(r["tasks"]) != silent, r
    installed = [r for r in gate if r["case"] == "installed" and r["tasks"]]
    assert len(installed) == 24 and all(":s4f0" in r["tasks"] for r in installed)


def test_committed_sweep_posts_routines_the_static_table_names() -> None:
    chain = rows("fx-chain-install.csv")
    core1 = {int(r["pc"], 16): r["run"] for r in chain if r["core"] == "1"}
    core2 = {int(r["pc"], 16): r["run"] for r in chain if r["core"] == "2"}
    sweep = rows("fx-enable-sweep.csv")
    assert len(sweep) == 177
    for r in sweep:
        assert posted(r), r
        if r["unit"] != "3":
            for pc in posted(r):
                assert pc in core1, r
                assert pc in NO_TWIN or core2.get(pc - 0x974) == core1[pc], r


def test_organ_unit_routines_are_the_synth_ones_shifted() -> None:
    sweep = rows("fx-enable-sweep.csv")
    synth = {(r["slot"], r["type"]): posted(r) for r in sweep if r["unit"] == "0"}
    for r in sweep:
        if r["unit"] == "3" and r["slot"] in ("Fx1", "Fx2", "Amp"):
            assert posted(r) == [pc + ORGAN_SHIFT for pc in synth[r["slot"], r["type"]]], r
