"""Unit tests for tools/lle_core_scripts.py (synthetic messages; the capture needs the firmware)."""

from __future__ import annotations

import json
from pathlib import Path

import arm_emu as ae
import arm_org_stream as aos
import lle_core_scripts as lcs
import pytest

CORE1, CORE2 = 0x28000000, 0x28800000


def msg(
    comm: int, dm: int, value: int, core: int = 2, path: int = 2, pc: int = 0x100
) -> ae.Message:
    """A path 2 message to `core` of `comm`, or a path 1 message (`path=1`) to DM word `dm`."""
    base = CORE2 if core == 2 else CORE1
    return ae.Message(path, comm, base + 4 * dm if path == 2 else dm, value, pc)


FX, PNO, ORG, SY, SMP = range(5)


def phases() -> dict[str, list[tuple[int, ae.Message]]]:
    return {
        "boot": [(0, msg(PNO, 0x10, 1, core=2)), (0, msg(SY, 0x92406, 0x2A, path=1))],
        "load": [(0, msg(PNO, 0x11, 2, core=2)), (3, msg(PNO, 0x12, 3, core=1))],
        "idle": [(5, msg(ORG, 0x13, 4, core=2))],
        "key1": [(2, msg(PNO, 0x14, 5, core=1)), (4, msg(SMP, 0x93936, 6, path=1))],
        "key1_off": [(1, msg(PNO, 0x15, 7, core=1))],  # not part of "key held"
    }


def test_boot_messages_keeps_only_boot_lines_and_skips_junk() -> None:
    log = "\n".join(
        [
            json.dumps({"phase": "boot", "comm": 3, "path": 1, "w1": "0x92406", "w2": "0x2a"}),
            json.dumps({"phase": "settle 1", "comm": 3, "path": 1, "w1": "0x1", "w2": "0x2"}),
            json.dumps({"phase": "boot", "comm": 1, "path": 2, "w1": "0x28000010", "w2": "7"}),
            json.dumps({"phase": "boot", "comm": 1}),  # no words
            "not json",
        ]
    )
    rows = lcs.boot_messages(log)
    assert [(t, m.chip, m.path, m.word1, m.word2) for t, m in rows] == [
        (0, "SY", 1, 0x92406, 0x2A),
        (0, "PNO", 2, 0x28000010, 7),
    ]


def test_timeline_puts_boot_at_pass_zero_and_phases_after_each_other() -> None:
    t = lcs.timeline(phases())
    by = {(e.phase, e.message.word2): e for e in t}
    assert by[("boot", 1)].pass_ == 0 and by[("boot", 0x2A)].pass_ == 0
    assert (by[("load", 2)].pass_, by[("load", 3)].tick) == (0, 3)
    assert by[("load", 3)].pass_ == aos.tick_to_pass(3)
    # idle starts after the 800 load ticks, key1 after 800 + 300
    assert by[("idle", 4)].tick == 805
    assert by[("key1", 5)].tick == 1102
    assert by[("key1", 5)].pass_ == aos.tick_to_pass(1102)
    assert not any(e.phase == "key1_off" for e in t), "the released key is not part of the script"


def test_timeline_skips_missing_phases_but_keeps_their_ticks() -> None:
    t = lcs.timeline({"key1": [(0, msg(PNO, 1, 1, core=1))]})
    assert [(e.phase, e.tick) for e in t] == [("key1", 1100)]


def test_route_follows_the_rust_router() -> None:
    assert lcs.route(msg(PNO, 0x10, 1, core=1)) == ("PNO", 1, 0x10)
    assert lcs.route(msg(ORG, 0x10, 1, core=2)) == ("ORG", 2, 0x10)
    assert lcs.route(msg(SY, 0x92406, 1, path=1)) == ("SY", 0, 0x92406)
    assert lcs.route(msg(SMP, 0x93936, 1, path=1)) == ("SMP", 0, 0x93936)
    # a wavetable store to the L2 window goes to core 2 of the chip as data word `byte >> 2`
    assert lcs.route(ae.Message(2, PNO, 0x20001000, 5, 0)) == ("PNO", 2, 0x20001000 >> 2)
    # a word beyond the core window, a path 1 store to a path 2 chip and an unknown comm: dropped
    assert lcs.route(msg(PNO, lcs.DM_WORDS, 1, core=1)) is None
    assert lcs.route(msg(PNO, 0x10, 1, path=1)) is None
    assert lcs.route(ae.Message(2, 7, CORE1, 1, 0)) is None
    assert lcs.route(msg(SY, 0x10, 1, core=1)) is None, "SY is a path 1 chip"


def test_reaches_selects_chip_and_core() -> None:
    assert lcs.reaches(msg(PNO, 1, 1, core=2), "PNO", 2)
    assert not lcs.reaches(msg(PNO, 1, 1, core=1), "PNO", 2)
    assert not lcs.reaches(msg(ORG, 1, 1, core=2), "PNO", 2)
    assert lcs.reaches(msg(SY, 0x92406, 1, path=1), "SY", 0)
    l2 = ae.Message(2, PNO, 0x20001000, 5, 0)
    assert lcs.reaches(l2, "PNO", 2) and not lcs.reaches(l2, "PNO", 1)


def test_an_l2_store_is_written_at_its_data_word() -> None:
    e = lcs.Entry(3, "boot", 0, ae.Message(2, ORG, 0x20001000, 0x3F800000, 0x10))
    assert lcs.render([e], flat=True) == "0 0x8000400 0x3f800000  # boot tick 0 pc 0x10\n"


def test_render_has_pass_word_value_and_the_origin_as_a_comment() -> None:
    e = lcs.Entry(43, "load", 2, msg(PNO, 0xE0000, 0x120CD0, core=2, pc=0xC001))
    assert lcs.render([e], flat=False) == "43 0xe0000 0x00120cd0  # load tick 2 pc 0xc001\n"
    assert lcs.render([e], flat=True).startswith("0 0xe0000 0x00120cd0")
    assert lcs.render([], flat=True) == ""


def test_the_stub_line_comes_first_and_only_for_the_org_presets() -> None:
    e = lcs.Entry(1, "load", 0, msg(PNO, 5, 6, core=2))
    text = lcs.render([e], flat=True, stub=True)
    assert text.splitlines()[0].startswith("0 0x3e021 0x1  # STUB (ASSUMED)")
    files, manifest = lcs.scripts(lcs.timeline(phases()))
    assert files["pno2.flat.script"].startswith("0 0x3e021 0x1")
    assert files["org2.flat.script"].startswith("0 0x3e021 0x1")
    assert not files["pno1.flat.script"].startswith("0 0x3e021")
    assert not files["sy.flat.script"].startswith("0 0x3e021")
    assert manifest["pno2"]["preset"] == "org" and manifest["pno1"]["preset"] == "pno"


def test_scripts_cover_every_core_that_has_a_message_and_no_other() -> None:
    files, manifest = lcs.scripts(lcs.timeline(phases()))
    assert sorted(manifest) == ["org2", "pno1", "pno2", "smp", "sy"]
    assert set(files) == {f"{s}{x}.script" for s in manifest for x in ("", ".flat")} - {
        f"{s}{x}.script" for s in ("fx1",) for x in ("", ".flat")
    }
    # PNO core 2: the boot word, the load word and the stub; the key adds nothing
    assert manifest["pno2"]["by_phase"] == {"boot": 1, "load": 1}
    assert manifest["pno2"]["messages"] == 3
    assert manifest["pno1"]["by_phase"] == {"load": 1, "key1": 1}
    assert manifest["sy"]["by_phase"] == {"boot": 1}
    flat = files["pno1.flat.script"].splitlines()
    assert [ln.split()[0] for ln in flat] == ["0", "0"], "flat: all at pass 0"
    assert [ln.split()[1] for ln in flat] == ["0x12", "0x14"], "in send order"


def test_digest_is_the_fnv1a_of_the_text_and_depends_on_every_byte() -> None:
    assert lcs.digest("") == "cbf29ce484222325"
    assert lcs.digest("a") == "af63dc4c8601ec8c"
    assert lcs.digest("ab") != lcs.digest("ba")
    files, manifest = lcs.scripts(lcs.timeline(phases()))
    assert manifest["pno1"]["flat_fnv1a64"] == lcs.digest(files["pno1.flat.script"])


def test_write_scripts_writes_the_files_and_a_manifest_without_words(tmp_path: Path) -> None:
    manifest = lcs.write_scripts(lcs.timeline(phases()), tmp_path / "out")
    out = tmp_path / "out"
    assert (out / "pno2.script").read_text("utf-8").count("\n") == 3
    on_disk = json.loads((out / "manifest.json").read_text("utf-8"))
    assert on_disk == json.loads(json.dumps(manifest))
    assert "0x00000002" not in (out / "manifest.json").read_text("utf-8")


@pytest.mark.parametrize("flat", [True, False])
def test_the_rust_parser_format_is_three_fields_before_the_comment(flat: bool) -> None:
    # `nord_sharc::runner::msg::parse_script`: PASS W1 W2, `#` starts a comment
    e = lcs.Entry(9, "key1", 3, msg(SMP, 0x93936, 0x3F800000, path=1))
    fields = lcs.render([e], flat=flat).split("#")[0].split()
    assert len(fields) == 3
    assert [int(f, 0) for f in fields][1:] == [0x93936, 0x3F800000]
