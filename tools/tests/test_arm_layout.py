"""Unit tests for tools/arm_layout.py on synthetic images (no firmware); the real images are
checked when `NS4_ARM_CODE_166` / `NS4_ARM_CODE_168` (paths of `bank0_CODE.bin`) are set."""

from __future__ import annotations

import os
import sys
import types
from pathlib import Path

import arm_layout as al
import numpy as np
import pytest

WORDS = 8000
# Cross-check tables: the addresses found by hand for v1.66 and mapped to v1.68 with
# `tools/fw_addr_map.py` (the same values as `Layout::V166` / `Layout::V168` in Rust).
V166 = {
    "flow_control": 0xC006CA48, "port_object_ptr": 0xC055B150, "comm_table": 0xC053F8A4,
    "operator_new": 0xC025D56C, "mmu_enable_mcr": 0xC0024624, "dsp_download": 0xC0241C58,
    "spi_download_block": 0xC0240548, "logger": 0xC0080314, "board_config_query": 0xC024BF70,
    "event_insert": 0xC001B67C, "text_measure": 0xC001B9D0, "spi_transfer": 0xC0066E64,
    "spi_count_check": 0xC02281F0, "init_array0": 0xC00002A4, "init_array1": 0xC024D1A0,
    "init_array2": 0xC024DC64, "init_array3": 0xC025DBBC, "app_thunk": 0xC025D524,
    "main_loop": 0xC00A0248, "irq_table": 0xC055F674, "spi_read4": 0xC00119A4,
    "spi_read2": 0xC00117E8, "detect_start": 0xC024D648, "detect_end": 0xC024D710,
    "wait_start": 0xC0075D38, "wait_end": 0xC0075D50, "board_attach": 0xC024DB74,
    "file_read": 0xC0094EA0, "dir_lookup": 0xC0096264, "sound_loader": 0xC00C0444,
    "sound_select": 0xC00AAA58, "gpio_poll_pc": 0xC006CD60, "status_poll_pc": 0xC00B658C,
    "sound_manager_vtable": 0xC02B06D0,
}  # fmt: skip
V168 = {
    "flow_control": 0xC006CA94, "port_object_ptr": 0xC055B4F0, "comm_table": 0xC053FC44,
    "operator_new": 0xC025D8D4, "mmu_enable_mcr": 0xC0024694, "dsp_download": 0xC0241FC0,
    "spi_download_block": 0xC02408B0, "logger": 0xC0080368, "board_config_query": 0xC024C2D8,
    "event_insert": 0xC001B6EC, "text_measure": 0xC001BA40, "spi_transfer": 0xC0066EB0,
    "spi_count_check": 0xC0228570, "init_array0": 0xC00002A4, "init_array1": 0xC024D508,
    "init_array2": 0xC024DFCC, "init_array3": 0xC025DF24, "app_thunk": 0xC025D88C,
    "main_loop": 0xC00A029C, "irq_table": 0xC055FA14, "spi_read4": 0xC0011A10,
    "spi_read2": 0xC0011854, "detect_start": 0xC024D9B0, "detect_end": 0xC024DA78,
    "wait_start": 0xC0075D8C, "wait_end": 0xC0075DA4, "board_attach": 0xC024DEDC,
    "file_read": 0xC0094EF4, "dir_lookup": 0xC00962B8, "sound_loader": 0xC00C0498,
    "sound_select": 0xC00AAAAC, "gpio_poll_pc": 0xC006CDAC, "status_poll_pc": 0xC00B65E0,
    "sound_manager_vtable": 0xC02B0A38,
}  # fmt: skip


def filler(n: int, seed: int) -> list[int]:
    return [0xE3000000 | ((i * 2654435761 + seed) & 0x000FFFFF) for i in range(n)]


def image(shift: int, bump: int) -> tuple[bytes, dict[str, int], list[al.Anchor]]:
    """One synthetic "version": planted functions, cell witnesses and init array; returns the
    bytes, the planted addresses and an anchor table built with `Image.hash_at`."""
    w = filler(WORDS, 77)
    addrs: dict[str, int] = {}
    anchors: list[al.Anchor] = []
    for i, name in enumerate(al.CODE_NAMES):
        pos = 400 + 150 * i + shift
        body = filler(16, 1000 + i)
        body[3] = 0xEB000000 | bump
        body[5] = 0xC0000000 + 0x1000 * (bump + 1)
        w[pos : pos + 16] = body
        addrs[name] = al.LOAD_BASE + 4 * pos
    for c, name in enumerate(al.CELL_NAMES):
        value = 0xC0500000 + 0x100 * c + 0x10 * bump
        for k in range(4):
            pos = 5000 + 40 * (c * 4 + k) + shift
            body = filler(16, 5000 + c * 4 + k)
            body[0], body[3] = 0xE59F0004, value
            w[pos : pos + 16] = body
        addrs[name] = value
    init = [al.INIT_ENTRY] + [al.LOAD_BASE + 4 * (p + shift) for p in (1100, 1150, 1200)]
    w[7000:7004] = init
    addrs.update({f"init_array{i}": a for i, a in enumerate(init)})
    vt_pos = 7010 + shift
    w[vt_pos] = addrs["sound_loader"]
    addrs["sound_manager_vtable"] = al.LOAD_BASE + 4 * vt_pos
    code = b"".join(x.to_bytes(4, "little") for x in w)
    img = al.Image(code)
    for name in al.CODE_NAMES:
        pos = (addrs[name] - al.LOAD_BASE) // 4
        anchors.append(al.Anchor("code", name, 8, img.hash_at(pos, 8)))
    for c, name in enumerate(al.CELL_NAMES):
        for k in range(4):
            pos = 5000 + 40 * (c * 4 + k) + shift
            anchors.append(al.Anchor("cell", name, 8, img.hash_at(pos, 8)))
    return code, addrs, anchors


def test_the_hash_equals_the_rust_pin_and_a_plain_int_computation():
    win = [0xE92D4010, 0xEB000010, 0xE59F0004, 0xC055B150, 0xE8BD8010]
    img = al.Image(b"".join(x.to_bytes(4, "little") for x in win))
    # pinned in `scan.rs::a_changed_instruction_breaks_the_match_and_the_hash_is_pinned`
    assert img.hash_at(0, 5) == 0x44EF7369DE6115C4
    masked = [0xEB000000 if w == 0xEB000010 else al.WILD if w == 0xC055B150 else w for w in win]
    plain = sum(m * pow(al.BASE, j, al.MOD) for j, m in enumerate(masked)) % al.MOD
    assert plain == img.hash_at(0, 5)


def test_mask_clears_branch_offsets_and_addresses_only():
    m = al.mask_words(np.array([0xEB123456, 0x0A000001, 0xC055B150, 0x80001000, 0xE3A00001]))
    assert [int(x) for x in m] == [0xEB000000, 0x0A000000, al.WILD, al.WILD, 0xE3A00001]


def test_a_window_is_found_wherever_it_sits_and_edges_are_refused():
    code, addrs, anchors = image(0, 1)
    moved, maddrs, _ = image(37, 2)
    img, mimg = al.Image(code), al.Image(moved)
    a = next(x for x in anchors if x.name == "logger")
    assert img.find(a.length, a.hash) == [(addrs["logger"] - al.LOAD_BASE) // 4]
    assert mimg.find(a.length, a.hash) == [(maddrs["logger"] - al.LOAD_BASE) // 4]
    assert img.hash_at(len(img) - 2, 4) is None and img.find(0, 0) == []
    assert img.ldr_literal(len(img)) is None and img.ldr_literal(0) is None


@pytest.mark.parametrize(("shift", "bump"), [(0, 1), (37, 2), (91, 3)])
def test_discovery_finds_every_planted_address(shift, bump):
    code, addrs, anchors = image(shift, bump)
    d = al.discover(code, anchors)
    assert d.found == addrs, d.why
    lay = al.resolve(code, anchors)
    assert lay.init_array == tuple(addrs[f"init_array{i}"] for i in range(4))
    assert lay.detect_range == (addrs["detect_start"], addrs["detect_end"])
    assert lay.wait_loop == (addrs["wait_start"], addrs["wait_end"])
    assert lay.flow_control == addrs["flow_control"]
    with pytest.raises(AttributeError):
        lay.nope  # noqa: B018


def test_a_missing_or_ambiguous_anchor_names_the_field():
    code, _, anchors = image(0, 1)
    with pytest.raises(al.LayoutError, match=r"logger: no anchor"):
        al.resolve(code, [a for a in anchors if a.name != "logger"])
    d = al.discover(code, anchors)
    dup = bytearray(code)
    at = d.found["flow_control"] - al.LOAD_BASE
    dup[at + 4096 : at + 4096 + 64] = code[at : at + 64]
    d2 = al.discover(bytes(dup), anchors)
    assert "flow_control" not in d2.found and "matches 2 places" in d2.why["flow_control"]


def test_cell_votes_tolerate_one_lost_witness_but_not_a_split():
    code, addrs, anchors = image(0, 1)
    b = bytearray(code)
    p = 4 * 5000
    b[p + 8 : p + 12] = (0xE1A00000).to_bytes(4, "little")  # witness 0 of cell 0 lost
    assert al.discover(bytes(b), anchors).found["port_object_ptr"] == addrs["port_object_ptr"]
    q = 4 * (5000 + 40 + 3)
    b[q : q + 4] = (0xC0512340).to_bytes(4, "little")  # witness 1 now loads another cell
    d = al.discover(bytes(b), anchors)
    assert "port_object_ptr" not in d.found and "disagree" in d.why["port_object_ptr"]


def test_the_init_array_needs_exactly_one_run():
    code, addrs, _ = image(0, 1)
    assert al.find_init_array(al.Image(code)) == [addrs[f"init_array{i}"] for i in range(4)]
    with pytest.raises(LookupError, match="0 init arrays"):
        al.find_init_array(al.Image(bytes(4096)))
    twice = bytearray(code)
    twice[28256:28272] = code[28000:28016]
    with pytest.raises(LookupError, match="2 init arrays"):
        al.find_init_array(al.Image(bytes(twice)))


def test_parse_anchors_skips_comments_and_names_bad_lines():
    got = al.parse_anchors("# c\n\ncode a 8 00000000000000ff  # t\ncell b 16 10\n")
    assert [(a.kind, a.name, a.length, a.hash) for a in got] == [
        ("code", "a", 8, 255),
        ("cell", "b", 16, 16),
    ]
    with pytest.raises(ValueError, match="line 1"):
        al.parse_anchors("weird a 8 00")


def test_the_shipped_table_has_every_field_and_the_rust_format():
    names = {a.name for a in al.load_anchors()}
    assert {*al.CODE_NAMES, *al.CELL_NAMES} == names
    assert set(al.FIELD_NAMES) == set(V166) == set(V168)


def test_bind_rewrites_the_constants_of_the_imported_modules():
    code, addrs, _ = image(0, 1)
    # a real-size image is needed: pad the planted one with filler that is no OS either
    big = code + b"".join(x.to_bytes(4, "little") for x in filler(300_000, 5))
    assert len(big) >= al.REAL_IMAGE_MIN
    anchors = image(0, 1)[2]
    mods = {n: types.SimpleNamespace() for n in al.BINDINGS} | {
        "arm_boot_full": types.SimpleNamespace(),
        "arm_panel": types.SimpleNamespace(),
    }
    real_load = al.load_anchors
    al.load_anchors = lambda path=al.ANCHORS_FILE: anchors  # type: ignore[assignment]
    saved = {n: sys.modules.get(n) for n in mods}
    try:
        sys.modules.update(mods)
        lay = al.bind(big)
    finally:
        al.load_anchors = real_load
        for n, m in saved.items():
            if m is None:
                sys.modules.pop(n, None)
            else:
                sys.modules[n] = m
    assert lay is not None
    assert mods["arm_boot"].APP_THUNK == addrs["app_thunk"]
    assert mods["arm_emu"].COMM_TABLE == addrs["comm_table"]
    assert mods["arm_dsp_return"].SPI_READN == addrs["spi_transfer"]
    assert mods["arm_steady"].MAIN_LOOP == addrs["main_loop"]
    assert mods["arm_boot_full"].INIT_ARRAY == lay.init_array
    assert mods["arm_boot_full"].TEXT_MEASURE == (addrs["text_measure"],)
    assert mods["arm_panel"].WAIT_LOOP == lay.wait_loop


def test_bind_rewrites_a_script_that_runs_as_main(monkeypatch):
    code, addrs, anchors = image(0, 1)
    big = code + b"".join(x.to_bytes(4, "little") for x in filler(300_000, 5))
    script = types.SimpleNamespace(__file__="/x/tools/arm_steady.py", MAIN_LOOP=1, IRQ_TABLE=2)
    for name in (*al.BINDINGS, "arm_panel"):  # never touch the real harness modules
        monkeypatch.setitem(sys.modules, name, types.SimpleNamespace())
    real_load, real_main = al.load_anchors, sys.modules["__main__"]
    sys.modules.pop("arm_steady")
    al.load_anchors = lambda path=al.ANCHORS_FILE: anchors  # type: ignore[assignment]
    sys.modules["__main__"] = script  # type: ignore[assignment]
    try:
        al.bind(big)
    finally:
        al.load_anchors, sys.modules["__main__"] = real_load, real_main
    assert (script.MAIN_LOOP, script.IRQ_TABLE) == (addrs["main_loop"], addrs["irq_table"])


def test_bind_leaves_synthetic_images_alone_and_refuses_unknown_real_ones(capsys):
    assert al.bind(b"\0" * 64) is None
    assert al.bind(bytes(al.REAL_IMAGE_MIN + 4096)) is None  # all zero: a test blob
    noise = b"".join(x.to_bytes(4, "little") for x in filler(al.REAL_IMAGE_MIN // 4 + 10, 3))
    with pytest.raises(al.LayoutError, match="unsupported Nord OS image"):
        al.bind(noise, strict=True)
    # lenient (what `ArmEmu` uses): the reason on stderr, constants untouched
    assert al.bind(noise) is None
    assert "Keeping the v1.66 addresses" in capsys.readouterr().err


def test_main_prints_a_table_and_reports_an_unreadable_image(tmp_path: Path, capsys):
    bad = tmp_path / "x.bin"
    bad.write_bytes(bytes(4096))
    assert al.main(["show", str(bad)]) == 1
    assert "unsupported Nord OS image" in capsys.readouterr().out


@pytest.mark.parametrize(
    ("var", "expected"), [("NS4_ARM_CODE_166", V166), ("NS4_ARM_CODE_168", V168)]
)
def test_real_images_give_the_reference_addresses(var, expected):
    path = os.environ.get(var)
    if not path or not Path(path).is_file():
        pytest.skip(f"{var} not set")
    assert al.resolve(Path(path).read_bytes()).fields == expected


def test_translate_value_rewrites_addresses_inside_plain_containers():
    t = {0xC000_1000: 0xC000_2000, 0xC000_3000: None}
    assert al.translate_value(0xC000_1000, t) == 0xC000_2000
    assert al.translate_value(0xC000_3000, t) == 0xC000_3000  # no equivalent: unchanged
    assert al.translate_value(True, t) is True
    assert al.translate_value((0xC000_1000, [0xC000_1000], "x"), t) == (
        0xC000_2000,
        [0xC000_2000],
        "x",
    )
    assert al.translate_value({0xC000_1000: {0xC000_1000}}, t) == {0xC000_2000: {0xC000_2000}}


def test_translate_modules_changes_once_and_reports_unmapped_names():
    import types

    t = {0xC000_1000: 0xC000_2000, 0xC000_3000: None}
    mod = types.ModuleType("arm_fake")
    mod.HOOK = 0xC000_1000
    mod.TABLE = {"a": 0xC000_3000}
    mod.NAME = "x"
    changed, stale = al.translate_modules({"arm_fake": mod}, t)
    assert (changed, stale) == (1, ["arm_fake.TABLE"])
    assert mod.HOOK == 0xC000_2000
    mod.HOOK = 0xC000_1000  # a second bind must not translate a module twice
    assert al.translate_modules({"arm_fake": mod}, t) == (0, [])
    assert mod.HOOK == 0xC000_1000


def test_committed_legacy_map_agrees_with_the_hand_checked_v168_layout():
    t = al.load_legacy_map()
    assert t[al.V166_FLOW_CONTROL] == 0xC006_CA94  # Layout::V168.flow_control (known.rs)
    pairs = {
        0xC055_B150: 0xC055_B4F0,  # port_object_ptr
        0xC024_1C58: 0xC024_1FC0,  # dsp_download
        0xC008_0314: 0xC008_0368,  # logger
        0xC001_B67C: 0xC001_B6EC,  # event_insert
    }
    for old, new in pairs.items():
        assert t[old] == new, hex(old)


def test_translate_modules_reaches_default_arguments_of_functions_and_methods():
    t = {0xC000_1000: 0xC000_2000}
    mod = types.ModuleType("arm_fake2")

    def fn(base=0xC000_1000, *, other=0xC000_1000, n=5):  # noqa: ANN001
        return base, other, n

    class Box:
        def method(self, at=0xC000_1000):  # noqa: ANN001
            return at

    fn.__module__ = Box.__module__ = Box.method.__module__ = "arm_fake2"
    mod.fn, mod.Box = fn, Box
    changed, _ = al.translate_modules({"arm_fake2": mod}, t)
    assert changed == 3
    assert fn() == (0xC000_2000, 0xC000_2000, 5)
    assert Box().method() == 0xC000_2000
