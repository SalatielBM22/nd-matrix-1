"""Unit tests for tools/arm_morph_census.py (pure helpers, no firmware)."""

from __future__ import annotations

import json
import struct
from pathlib import Path

import arm_morph_census as mc


def test_find_words_returns_aligned_hits_in_address_order() -> None:
    blob = bytearray(24)
    struct.pack_into("<I", blob, 4, 0x11223344)
    struct.pack_into("<I", blob, 16, 0xAABBCCDD)
    blob[9:13] = struct.pack("<I", 0x11223344)  # unaligned: ignored
    hits = mc.find_words(bytes(blob), {0x11223344, 0xAABBCCDD}, base=0x1000)
    assert hits == [(0x1004, 0x11223344), (0x1010, 0xAABBCCDD)]


def test_read_window_clips_regions_and_zero_fills_gaps() -> None:
    memory = {100: bytes(range(10)), 120: bytes([7] * 20)}

    def mem_read(address: int, size: int) -> bytes:
        for begin, data in memory.items():
            if begin <= address < begin + len(data):
                return data[address - begin : address - begin + size]
        raise AssertionError(f"read outside a region at {address}")

    regions = [(100, 109, 7), (120, 139, 7)]
    out = mc.read_window(regions, mem_read, 105, 125)
    assert out == bytes(range(5, 10)) + bytes(10) + bytes([7] * 5)


def test_depth_row_drops_cells_without_depth() -> None:
    assert mc.depth_row("synth4", "x", (64, (0, 0, 0))) is None
    assert mc.depth_row("synth4", "x", (64, (0, -3, 0))) == ["synth4", "x", 64, 0, -3, 0]


def test_program_members_are_the_sorted_programs() -> None:
    names = ["Program/B/b.ns4p", "Synth/a.ns4y", "Program/A/a.ns4p", "Program/A/"]
    assert mc.program_members(names) == ["Program/A/a.ns4p", "Program/B/b.ns4p"]


def test_resume_and_load_skip_cut_lines_and_keep_the_last_record(tmp_path: Path) -> None:
    out = tmp_path / "census.jsonl"
    assert mc.done_programs(out) == set()
    rows = [{"program": "b"}, {"program": "a", "cells": []}, {"program": "b", "cells": [1]}]
    out.write_text("".join(json.dumps(r) + "\n" for r in rows) + '{"program": "c', "utf-8")
    assert mc.done_programs(out) == {"a", "b"}
    assert mc.load_rows(out) == [{"program": "a", "cells": []}, {"program": "b", "cells": [1]}]


def test_store_kind_strips_the_number() -> None:
    assert mc.store_kind("synth4") == "synth"
    assert mc.store_kind("fx11") == "fx"
    assert mc.store_kind("common") == "common"


def record() -> dict:
    return {
        "program": "p1",
        "cells": [
            ["synth0", "Edt_A", 10, 5, 0, 0],
            ["synth1", "Edt_A", 10, 0, 7, 0],
            ["fx0", "Edt_B", 1, 0, 0, 3],
        ],
        "moves": [["wheel", "synth0", "Edt_A", 15 << 16], ["at", "synth1", "Edt_A", 17 << 16]],
    }


def test_summarise_counts_programs_per_parameter_and_source() -> None:
    other = {"program": "p2", "cells": [["synth2", "Edt_A", 0, 1, 1, 0]]}
    assert mc.summarise([record(), other]) == [
        ("fx", "Edt_B", 1, 0, 0, 1),
        ("synth", "Edt_A", 2, 2, 2, 0),
    ]


def test_unmoved_lists_depths_the_firmware_never_dispatched() -> None:
    assert mc.unmoved(record()) == [["fx0", "Edt_B", "pedal", 3]]


def test_unmoved_leaves_out_the_mirror_stores() -> None:
    assert mc.mirrored("fx6") and mc.mirrored("ext2") and not mc.mirrored("fx5")
    rec = {"program": "p", "cells": [["fx7", "Edt_B", 1, 4, 0, 0], ["ext0", "Edt_C", 1, 4, 0, 0]]}
    assert mc.unmoved(rec) == []


def test_report_counts_errors_and_unmoved_parameters() -> None:
    lines = mc.report_lines([record(), {"program": "bad", "error": "boom"}])
    assert lines[0] == "2 programs, 1 errors"
    assert lines[1] == "1 programs with at least one depth"
    assert any(line.startswith("synth") and "Edt_A" in line for line in lines)
    assert lines[-1] == "not moved: fx Edt_B in 1 programs"
