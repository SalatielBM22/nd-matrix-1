import os
import struct
import sys
from pathlib import Path

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import check_cces_boot as c  # noqa: E402


def isa_blob(words):
    """File layout of ISA words: least significant parcel first."""
    out = b""
    for w in words:
        out += struct.pack("<3H", w & 0xFFFF, (w >> 16) & 0xFFFF, (w >> 32) & 0xFFFF)
    return out


def test_isa_words_reverse_the_parcels_into_the_listing_order():
    blob = isa_blob([0x06BE0408C091, 0])
    assert c.isa_words(blob, 0, 2) == ["06be0408c091", "000000000000"]
    assert c.isa_words(b"\xff" * 6 + blob, 6, 1) == ["06be0408c091"]


def test_parse_listing_reads_address_word_and_text():
    text = "label:\n0008c005   06be0408c091   call user_init (db);\nnoise line\n"
    assert c.parse_listing(text) == [(0x8C005, "06be0408c091", "call user_init (db);")]


def test_compare_words_counts_identical_and_lists_the_differences():
    z = c.ZERO_WORD
    fw = [z, "aaaaaaaaaaaa", "bbbbbbbbbbbb", z]
    ref = {0: z, 1: "aaaaaaaaaaaa", 2: "cccccccccccc", 3: "dddddddddddd", 9: z}
    r = c.compare_words(fw, ref)
    assert r == {"words": 4, "identical": 2, "identical_nonzero": 1, "different": [2, 3]}


def test_runs_and_pair_identical():
    assert c.runs([1, 2, 3, 7, 9, 10]) == [(1, 3), (7, 7), (9, 10)]
    assert c.runs([]) == []
    assert c.pair_identical({0: "a", 1: "b", 2: "c"}, {0: "a", 1: "x"}) == 1


def test_slot_class_names_nops_returns_and_jumps():
    assert c.slot_class(c.ZERO_WORD) == "nop"
    assert c.slot_class("0b3e00000000") == "rti"
    assert c.slot_class("063e001211e3") == "jump"
    assert c.slot_class("073e00000000") == "jump"
    assert c.slot_class("14240000abcd") == "1424"


def elf(sections):
    """A 32-bit ELF with `(type, flags, bytes)` sections and a null section 0."""
    body, hdrs = b"", [struct.pack("<10I", *([0] * 10))]
    for typ, flags, data in sections:
        off = 52 + len(body)
        body += data
        hdrs.append(struct.pack("<10I", 0, typ, flags, 0, off, len(data), 0, 0, 1, 0))
    head = bytearray(52)
    head[:4] = b"\x7fELF"
    struct.pack_into("<I", head, 0x20, 52 + len(body))
    struct.pack_into("<H", head, 0x30, len(hdrs))
    return bytes(head) + body + b"".join(hdrs)


def test_elf_exec_sections_keeps_only_executable_progbits():
    blob = elf([(1, 4, b"CODE1234"), (1, 2, b"DATA"), (8, 4, b"BSS!"), (1, 4, b"")])
    assert c.elf_exec_sections(blob) == [b"CODE1234"]


def test_windows_skip_flat_runs_and_search_counts_hits():
    sec = bytes([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]) + b"\x00" * 12
    w = c.windows(sec)
    assert bytes(range(1, 9)) in w and bytes(range(3, 11)) in w
    assert all(len(set(x)) >= 3 for x in w)
    assert c.search(w, b"zz" + bytes(range(1, 9)) + b"zz") == 1
    ctrl = {bytes(b ^ 0x5A for b in x) for x in w}
    assert c.search(ctrl, bytes(range(1, 9))) == 0


def test_main_is_a_no_op_without_cces(tmp_path: Path, monkeypatch, capsys):
    monkeypatch.setattr(
        sys, "argv", ["check_cces_boot.py", "windows", "x.bin", "--cces", str(tmp_path)]
    )
    assert c.main() == 0
    assert "not installed" in capsys.readouterr().err
