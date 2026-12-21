"""Unit tests for tools/arm_bulk_tables.py (pure helpers; the boot capture needs the firmware)."""

from __future__ import annotations

import json
import os
from pathlib import Path

import arm_bulk_tables as bt
import arm_emu as ae
import arm_layout as al
import pytest

PNO2 = ae.PORT2_BASE + 0x10  # path 2 port of comm 1 (PNO, pad byte 1)
SMP1 = ae.PORT1_BASE + 0x40  # path 1 port of comm 4 (SMP)


def pno_writes(dm: int, value: int, pc: int = 0x100) -> list[tuple[int, int, int]]:
    """The three stores of one PNO core 1 path 2 message."""
    return [(PNO2, 0x28000000 + 4 * dm, pc), (PNO2, 0, pc), (PNO2, value, pc)]


def test_region_of_names_every_window() -> None:
    code, sram = 0x1000, 0x100
    assert bt.region_of(0xC0000010, code, sram) == "bank0_CODE"
    assert bt.region_of(0xC0001000, code, sram) == "bss_runtime"
    assert bt.region_of(0x80000010, code, sram) == "bank0_SRAM"
    assert bt.region_of(0x80000200, code, sram) == "sram_runtime"
    assert bt.region_of(0x90001000, code, sram) == "heap_runtime"
    assert bt.region_of(0x01C41000, code, sram) == "device"
    assert bt.region_of(0x12345678, code, sram) == "other"


def test_fingerprint_depends_on_words_not_on_python_ints() -> None:
    assert bt.fingerprint([1, 2, 3]) == bt.fingerprint([1, 2, 3])
    assert bt.fingerprint([1, 2, 3]) != bt.fingerprint([1, 2, 4])
    assert len(bt.fingerprint([0])) == 16


def test_group_indexed_returns_last_store_index_and_drops_partial_groups() -> None:
    writes = pno_writes(0x10, 0xAA) + pno_writes(0x11, 0xBB)[:2]
    grouped = bt.group_indexed(writes)
    assert len(grouped) == 1
    message, index = grouped[0]
    assert (message.chip, message.core, message.dm_word, message.word2) == ("PNO", 1, 0x10, 0xAA)
    assert index == 2


def test_group_indexed_keeps_a_message_split_across_a_phase_boundary() -> None:
    writes = pno_writes(0x20, 7)
    phases = [("boot", 1), ("settle 1", len(writes))]
    msgs = bt.phase_messages(writes, phases)
    assert [(p.message.dm_word, p.phase) for p in msgs] == [(0x20, "settle 1")]


def test_group_indexed_path1_two_words() -> None:
    grouped = bt.group_indexed([(SMP1, 0x93936, 1), (SMP1, 0x3F800000, 2)])
    assert grouped[0][0].chip == "SMP"
    assert grouped[0][0].path == 1
    assert grouped[0][0].dm_word == 0x93936


def test_phase_of_clamps_to_the_last_phase() -> None:
    phases = [("init", 3), ("boot", 10)]
    assert bt.phase_of(0, phases) == "init"
    assert bt.phase_of(3, phases) == "boot"
    assert bt.phase_of(99, phases) == "boot"


def test_final_state_last_write_wins_and_fingerprint_is_stable() -> None:
    msgs = [pm.message for pm in bt.phase_messages(pno_writes(5, 1) + pno_writes(5, 2), [("b", 9)])]
    state = bt.final_state(msgs)
    assert state == {("PNO", 1, 2, 5): 2}
    count, sha = bt.state_fingerprint(state, "PNO", 1)
    assert count == 1
    assert sha == bt.fingerprint([5, 2])
    assert bt.state_fingerprint(state, "ORG", 1) == (0, "")


def test_summarise_groups_settle_windows_together() -> None:
    writes = pno_writes(1, 0) + pno_writes(2, 9) + pno_writes(3, 4)
    phases = [("boot", 3), ("settle 1", 6), ("settle 2", 9)]
    rows = bt.summarise(bt.phase_messages(writes, phases))
    by = {r["phase"]: r for r in rows}
    assert by["boot"]["messages"] == 1
    assert by["boot"]["zero_values"] == 1
    assert by["settle"]["messages"] == 2
    assert by["settle"]["distinct_words"] == 2


def test_bulk_and_transfer_rows() -> None:
    call = bt.BulkCall(0x95471, 0xC027C10C, 32, "bank0_CODE", "abc", 0xC00228F8)
    row = bt.bulk_rows([call])[0]
    assert row["dm_word"] == "0x95471"
    assert row["region"] == "bank0_CODE"
    t = bt.Transfer("spi_transfer", 0xC0001234, (1, 2, 3, 4), "settle 3", (0xC0440000, 8))
    rows = bt.transfer_rows([t, t, bt.Transfer("dsp_image_download", 0xC0241C58, (0,) * 4, "boot")])
    assert len(rows) == 2
    spi = next(r for r in rows if r["stub"] == "spi_transfer")
    assert (spi["caller_lr"], spi["phase"], spi["calls"]) == ("0xc0001234", "settle", 2)
    assert spi["first_args"] == ["0x1", "0x2", "0x3", "0x4"]
    assert spi["first_obj"] == ["0xc0440000", "0x8"]


def test_replay_script_selects_core_and_path() -> None:
    msgs = [pm.message for pm in bt.phase_messages(pno_writes(0x30, 0xDEAD), [("b", 3)])]
    assert bt.replay_script(msgs, "PNO", 1) == "0 0x30 0x0000dead\n"
    assert bt.replay_script(msgs, "PNO", 2) == ""
    assert bt.replay_script(msgs, "ORG", 1) == ""


def test_messages_jsonl_round_trips_through_arm_emu() -> None:
    pm = bt.phase_messages(pno_writes(0x44, 0x1234), [("boot", 3)])
    text = bt.messages_jsonl(pm)
    assert json.loads(text.splitlines()[0])["phase"] == "boot"
    back = ae.messages_from_jsonl(text)
    assert (back[0].dm_word, back[0].word2) == (0x44, 0x1234)


def l2_writes(byte_address: int, value: int) -> list[tuple[int, int, int]]:
    """One L2 block store: `(byte address, pad 0, value)` on the PNO path 2 port."""
    return [(PNO2, byte_address, 0x200), (PNO2, 0, 0x200), (PNO2, value, 0x200)]


def test_l2_stores_are_separate_from_dm_words() -> None:
    writes = l2_writes(0x200C0000, 0xFB50F8BD) + l2_writes(0x200C0004, 0xFDBE) + pno_writes(3, 1)
    msgs = [pm.message for pm in bt.phase_messages(writes, [("boot", 99)])]
    assert [bt.is_l2_word(m) for m in msgs] == [True, True, False]
    assert [bt.is_dsp_word(m) for m in msgs] == [False, False, True]
    assert bt.final_state(msgs) == {("PNO", 1, 2, 3): 1}
    count, sha = bt.l2_fingerprint(msgs, "PNO")
    assert count == 2
    assert sha == bt.fingerprint([0x200C0000, 0xFB50F8BD, 0x200C0004, 0xFDBE])
    assert bt.l2_fingerprint(msgs, "ORG") == (0, "")
    assert bt.replay_script(msgs, "PNO", 1) == "0 0x3 0x00000001\n"


def test_summarise_counts_l2_and_other_words() -> None:
    writes = l2_writes(0x200C0000, 5) + [(PNO2, 0x90000000, 1), (PNO2, 0, 1), (PNO2, 7, 1)]
    rows = bt.summarise(bt.phase_messages(writes, [("boot", 99)]))
    assert sum(r["messages"] for r in rows) == 2
    assert sum(r["l2_words"] for r in rows) == 1
    assert sum(r["other_words"] for r in rows) == 1


def test_stub_names_follows_rebound_addresses(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(bt, "DSP_DOWNLOAD", 0xC0241FC0)
    monkeypatch.setattr(bt, "SPI_DOWNLOAD_BLOCK", 0xC02408B0)
    monkeypatch.setattr(bt, "SPI_TRANSFER", 0xC0066EB0)
    assert bt.stub_names() == {
        0xC0241FC0: "dsp_image_download",
        0xC02408B0: "spi_download_block",
        0xC0066EB0: "spi_transfer",
    }


def test_find_bulk_sender_refuses_missing_image() -> None:
    with pytest.raises(al.LayoutError, match="bulk_sender"):
        bt.find_bulk_sender(b"\x00" * 256)


def test_v166_and_v168_boot_equal_final_state_and_boot_order() -> None:
    envs = ("NS4_ARM_CODE_166", "NS4_ARM_SRAM_166", "NS4_ARM_CODE_168", "NS4_ARM_SRAM_168")
    paths = [os.environ.get(k) for k in envs]
    if not all(paths):
        pytest.skip("NS4_ARM_CODE_166/168 and NS4_ARM_SRAM_166/168 not set")
    pytest.importorskip("unicorn")
    c66, s66, c68, s68 = (Path(p) for p in paths)
    log66, _ = bt.capture_boot(c66, s66, windows=4)
    log68, _ = bt.capture_boot(c68, s68, windows=4)
    m66 = [pm.message for pm in log66.messages]
    m68 = [pm.message for pm in log68.messages]
    assert bt.final_state(m66) == bt.final_state(m68)
    boot66 = [
        (pm.message.chip, pm.message.core, pm.message.path, pm.message.dm_word, pm.message.word2)
        for pm in log66.messages
        if pm.phase == "boot" and bt.is_dsp_word(pm.message)
    ]
    boot68 = [
        (pm.message.chip, pm.message.core, pm.message.path, pm.message.dm_word, pm.message.word2)
        for pm in log68.messages
        if pm.phase == "boot" and bt.is_dsp_word(pm.message)
    ]
    assert boot66 == boot68


def test_order_fingerprint_distinguishes_reordered_writes_with_same_final_state() -> None:
    a = [
        pm.message
        for pm in bt.phase_messages(
            pno_writes(5, 1) + pno_writes(5, 2) + pno_writes(5, 1), [("b", 9)]
        )
    ]
    b = [
        pm.message
        for pm in bt.phase_messages(
            pno_writes(5, 2) + pno_writes(5, 1) + pno_writes(5, 1), [("b", 9)]
        )
    ]
    assert bt.final_state(a) == bt.final_state(b)
    assert bt.order_fingerprint(a, "PNO", 1) != bt.order_fingerprint(b, "PNO", 1)


def test_verify_boot_traffic_gates_state_and_order() -> None:
    msgs = [pm.message for pm in bt.phase_messages(pno_writes(5, 1) + pno_writes(6, 2), [("b", 6)])]
    st = bt.final_state(msgs)
    w, s_sha = bt.state_fingerprint(st, "PNO", 1)
    n, o_sha = bt.order_fingerprint(msgs, "PNO", 1)
    ref = {
        "state": {"PNO/1": {"words": w, "sha": s_sha}},
        "order": {"PNO/1": {"messages": n, "sha": o_sha}},
    }
    assert bt.verify_boot_traffic(msgs, ref) == []

    bad = [pm.message for pm in bt.phase_messages(pno_writes(6, 2) + pno_writes(5, 1), [("b", 6)])]
    mismatches = bt.verify_boot_traffic(bad, ref)
    assert len(mismatches) == 1 and "order PNO/1" in mismatches[0]


def test_optional_boot_traffic_gate_on_real_images() -> None:
    if os.environ.get("NS4_BOOT_GATE") != "1":
        pytest.skip("optional boot traffic gate off by default (set NS4_BOOT_GATE=1)")
    envs = ("NS4_ARM_CODE_166", "NS4_ARM_SRAM_166")
    paths = [os.environ.get(k) for k in envs]
    if not all(paths):
        pytest.skip("NS4_ARM_CODE_166 / NS4_ARM_SRAM_166 not set")
    pytest.importorskip("unicorn")
    log, _ = bt.capture_boot(Path(paths[0]), Path(paths[1]), windows=12)
    mismatches = bt.verify_boot_traffic([p.message for p in log.messages])
    assert mismatches == [], f"this OS differs from the embedded Leslie words: {mismatches}"


def test_capture_takes_an_optional_program_eeprom() -> None:
    ap = bt.build_parser()
    ns = ap.parse_args(["capture", "code.bin", "sram.bin"])
    assert ns.eeprom is None, "blank store by default"
    ns = ap.parse_args(["capture", "code.bin", "sram.bin", "--eeprom", "e.bin"])
    assert str(ns.eeprom) == "e.bin"


def _stub_boot_modules(monkeypatch: pytest.MonkeyPatch, tmp_path: Path):
    """Stand-ins for the ARM boot modules: a program EEPROM makes `Session.boot` store one
    port word (the recalled program write), a blank `prepare` boot stores none."""
    import sys
    import types

    seen: dict[str, object] = {"eeprom": None, "prepared": False}

    class FakeEmu:
        def __init__(self) -> None:
            self.port_writes: list[tuple[int, int, int]] = []
            self.pad = (1, 1, 1, 0, 0)
            self.null_calls: list[int] = []
            self.auto_mapped: list[int] = []
            self.poll_hits: dict[int, int] = {}

        def install_dsp_ports(self) -> None:
            pass

    class FakeSession:
        def __init__(self, code: Path, sram: Path) -> None:
            self.emu = FakeEmu()

        def load_eeproms(self, data: bytes) -> None:
            seen["eeprom"] = data

        def boot(self) -> int:
            self.emu.port_writes.append((0x1000, 0xDC000000, 0))  # the recalled cutoff word
            return 0x1234

    st = types.SimpleNamespace(
        MAIN_LOOP=0x1234,
        boot_to_main_loop=lambda emu: (0x1234, 0, None),
        enable_real_timer=lambda emu: None,
        run_ticking=lambda emu, n: None,
    )

    def prepare(code: Path, sram: Path) -> FakeEmu:
        seen["prepared"] = True
        return FakeEmu()

    for name, mod in (
        ("arm_boot_full", types.SimpleNamespace(prepare=prepare)),
        ("arm_screens", types.SimpleNamespace(Session=FakeSession)),
        ("arm_steady", st),
    ):
        monkeypatch.setitem(sys.modules, name, mod)
    monkeypatch.setattr(bt.al, "bind", lambda *a, **k: None)
    monkeypatch.setattr(bt, "find_bulk_sender", lambda code: None)
    monkeypatch.setattr(bt, "instrument", lambda *a, **k: None)
    monkeypatch.setattr(bt, "real_port_capture", lambda emu: None)
    (tmp_path / "code.bin").write_bytes(b"\0" * 16)
    (tmp_path / "sram.bin").write_bytes(b"\0" * 16)
    return seen


def test_capture_boot_with_an_eeprom_boots_the_program_store(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    seen = _stub_boot_modules(monkeypatch, tmp_path)
    ee = tmp_path / "e.bin"
    ee.write_bytes(b"PROGRAM-EEPROM")
    log, emu = bt.capture_boot(tmp_path / "code.bin", tmp_path / "sram.bin", windows=1, eeprom=ee)
    assert seen["eeprom"] == b"PROGRAM-EEPROM", "the EEPROM image must reach the session"
    assert seen["prepared"] is False, "the blank prepare path must not run"
    boot_end = dict(log.phases)["boot"]
    assert boot_end == 1 and emu.port_writes[0][1] == 0xDC000000, "the program write is kept"


def test_capture_boot_without_an_eeprom_stays_blank(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    seen = _stub_boot_modules(monkeypatch, tmp_path)
    log, emu = bt.capture_boot(tmp_path / "code.bin", tmp_path / "sram.bin", windows=1)
    assert seen["prepared"] is True and seen["eeprom"] is None
    assert emu.port_writes == [] and dict(log.phases)["boot"] == 0
