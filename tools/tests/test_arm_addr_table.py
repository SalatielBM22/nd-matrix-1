import csv
import struct

import arm_addr_table as at
import arm_layout as al

BASE = at.LOAD_BASE


def image(ws: list[int]) -> bytes:
    return struct.pack(f"<{len(ws)}I", *ws)


def filler(n: int, seed: int) -> list[int]:
    """Deterministic non-branch words."""
    return [0xE1A0_0000 | ((seed * 2654435761 + i * 40503) & 0xFFFF) for i in range(n)]


FUNC = [0xE92D_4010, *filler(24, 3), 0xE8BD_8010]


def test_literals_are_distinct_sorted_and_case_insensitive(tmp_path):
    a, b = tmp_path / "a.py", tmp_path / "b.py"
    a.write_text("X = 0xC0001000\nY = 0xc0000010  # again 0xC0001000\n", encoding="utf-8")
    b.write_text("Z = 0xC0001000\nW = 0x12345678\n", encoding="utf-8")
    assert at.literals([a, b]) == [0xC000_0010, 0xC000_1000]


def test_map_bytes_needs_a_unique_nonzero_window():
    old = image([0] * 8 + FUNC + [0] * 8)
    new = image([0] * 12 + FUNC + [0] * 8)
    at_old = BASE + 4 * 8
    assert at.map_bytes(old, new, at_old) == (BASE + 4 * 12, 32)
    assert at.map_bytes(old, image([0] * 64), at_old) is None  # not present
    assert at.map_bytes(old, image(FUNC + FUNC), at_old) is None  # twice: ambiguous
    assert at.map_bytes(old, new, BASE + 4 * (8 + len(FUNC))) is None  # zero or short window


def test_map_delta_tries_neighbour_deltas_and_checks_the_words():
    old = image([0] * 8 + FUNC)
    new = image([0] * 12 + FUNC)
    a = BASE + 4 * 8 + 4 * 3
    assert at.map_delta(old, new, a, [0, 16]) == (a + 16, 16)
    assert at.map_delta(old, new, a, [0, 4]) is None  # wrong delta: words differ
    assert at.map_delta(old, new, BASE + 4 * 8 + 4 * 20, [16]) is None  # window past the end


def test_build_marks_each_address_by_how_it_was_found(tmp_path):
    old = image([0] * 8 + FUNC + [0] * 40)
    new = image([0] * 12 + FUNC + [0] * 40)
    rows = at.build(old, new, [BASE + 4 * 8, BASE + 4 * 8 + 4 * 3, BASE + 4 * 400])
    by = {r[0]: r for r in rows}
    assert by[BASE + 4 * 8][1] == BASE + 4 * 12
    assert by[BASE + 4 * 8 + 4 * 3][1] == BASE + 4 * 15
    assert by[BASE + 4 * 400][1:] == (None, "unmapped", 0)
    out = tmp_path / "t.csv"
    at.write_csv(rows, out)
    table = al.load_legacy_map(out)
    assert table[BASE + 4 * 8] == BASE + 4 * 12 and table[BASE + 4 * 400] is None
    assert next(csv.reader(out.open()))[:2] == ["v166", "v168"]


def test_main_writes_the_table(tmp_path, capsys):
    (tmp_path / "old.bin").write_bytes(image([0] * 8 + FUNC))
    (tmp_path / "new.bin").write_bytes(image([0] * 12 + FUNC))
    s = tmp_path / "s_arm.py"
    s.write_text("A = 0xC0000020\n", encoding="utf-8")
    out = tmp_path / "t.csv"
    argv = [str(tmp_path / "old.bin"), str(tmp_path / "new.bin"), "--out", str(out)]
    assert at.main([*argv, "--scripts", str(s)]) == 0
    assert "1 addresses" in capsys.readouterr().out
    assert al.load_legacy_map(out) == {0xC000_0020: 0xC000_0030}
