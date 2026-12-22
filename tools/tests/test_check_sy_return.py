from __future__ import annotations

import struct

import check_sy_return as sy
import pytest

SRC = """
pub const VOICES: u32 = 56;
const IDLE_MASK: u32 = 0x92196;
pub const STATE_IDLE: u32 = 0x1C_07B0;
pub const STATE_RESET: u32 = 0x1C_0794;
pub const STATE_PREPARE: u32 = 0x1C_07CD;
pub const STATE_GO: u32 = 0x1C_084C;
pub const IDLE_STATES: [u32; 2] = [0x1C07B0, 0x1C0794];
pub const BUSY_STATES: [u32; 2] = [0x1C07CD, 0x1C084C];
"""
CODE = struct.pack("<4I", 0x1C07B0, 0x1C0794, 0x1C07CD, 0x1C084C)


def test_rust_constants_are_read_as_numbers_and_lists():
    assert sy.rust_const(SRC, "STATE_IDLE") == [0x1C07B0]
    assert sy.rust_const(SRC, "BUSY_STATES") == [0x1C07CD, 0x1C084C]
    assert sy.rust_const(SRC, "MISSING") is None


def test_operands_of_decoded_text():
    assert sy.operand("I3 = 0x92426") == 0x92426
    assert sy.dm_operand("DM(0xffffffee, I3) = R0") == -18
    with pytest.raises(ValueError):
        sy.dm_operand("NOP")


def test_measure_joins_the_loop_base_and_the_field_offset(monkeypatch):
    text = {
        sy.LOOP_BASE: "I3 = 0x92426",
        sy.LOOP_STRIDE: "M5 = 0x38",
        sy.LOOP_COUNT: "DO (PC, 12) UNTIL LCE, LCNTR = 56",
        sy.STAGE_WRITE: "DM(0xffffffee, I3) = R0",
        sy.IDLE_MASK_ZERO: "DM(0x92196) = R0",
        sy.IDLE_MASK_SET: "DM(0x92196) = R0",
        sy.RELEASE_MASK_ZERO: "DM(0x9219a) = R0",
        sy.RELEASE_MASK_SET: "DM(0x9219a) = R0",
    }
    monkeypatch.setattr(sy, "decode_at", lambda _sram, a: text[a])
    got = sy.measure(b"")
    assert got["STATE_BASE"] == [0x92414]
    assert (got["VOICES"], got["STATE_STRIDE"]) == ([56], [0x38])
    text[sy.IDLE_MASK_ZERO] = "DM(0x92000) = R0"
    with pytest.raises(ValueError):
        sy.measure(b"")


def test_a_word_of_the_arm_image_must_be_aligned():
    assert sy.arm_holds(CODE, 0x1C07CD)
    assert not sy.arm_holds(b"\0" + CODE, 0x1C07CD)


def test_compare_reports_each_disagreement():
    assert sy.compare(CODE, [SRC], {"VOICES": [56], "IDLE_MASK": [0x92196]}) == []
    bad = sy.compare(CODE[:12], [SRC], {"VOICES": [55]})
    assert [line.split(":")[0] for line in bad] == ["VOICES", "STATE_GO"]


def test_without_the_image_the_tool_skips(tmp_path, capsys):
    assert sy.main([str(tmp_path / "none.bin")]) == 0
    assert capsys.readouterr().out.startswith("SKIPPED")


def test_every_declaration_and_the_state_word_are_compared():
    other = "pub const VOICES: u32 = 40;\n"
    bad = sy.compare(CODE, [SRC, other], {"VOICES": [56]})
    assert bad == ["VOICES: source [40], image [56]"]
    live = "pub const REC_BASE: u32 = 0x9_2400;\npub const STATE_WORD: u32 = REC_BASE + 0x14;\n"
    assert sy.state_word(live) == 0x92414
    assert sy.compare(CODE, [SRC, live], {"STATE_BASE": [0x92414]})[0].startswith("STATE_BASE")
    wrong = live.replace("0x14", "0x18")
    assert any(
        x.startswith("STATE_WORD") for x in sy.compare(CODE, [wrong], {"STATE_BASE": [0x92414]})
    )
