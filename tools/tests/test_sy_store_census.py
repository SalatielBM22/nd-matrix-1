"""Unit tests for tools/sy_store_census.py (synthetic listing, no firmware needed)."""

from __future__ import annotations

import sy_store_census as c

LISTING = """\
1C0600 0f15 0009 354a  i5=0x9354a
1C0603 1100 0009 3590  dm(0x93590)=r0
1C0605 1100 0009 354e  dm(0x9354e)=r1
1C0607 9608 0896  i1=dm(0x93dec)
1C0609 9708 0001  dm(0x1,i1)=r0
1C060B 0f13 0009 2426  i3=0x92426
1C060E 9708 0013  dm(0x13,i3)=r0
1C0610 0f13 0009 3500  i3=0x93500
1C0613 9708 0004  dm(0x4,i3)=r0
1C0615 0aff  rts (db,lr)
1C0616 5abe c000 0000  dm(i5,m2)=r0 (LW)
1C0618 713f 88bf  i1=i3
1C061A 9708 0001  dm(0x1,i1)=r0
1C061C 6e3f 0001  r1=dm(0x1,i3)
"""


def _by_pc(stores: list[c.Store]) -> dict[int, c.Store]:
    return {s.pc: s for s in stores}


def test_parse_listing_skips_non_rows() -> None:
    rows = c.parse_listing("header\n" + LISTING)
    assert len(rows) == 14
    assert rows[0] == (0x1C0600, "i5=0x9354a")


def test_absolute_store_in_the_window_is_a_hit() -> None:
    s = _by_pc(c.census(c.parse_listing(LISTING)))
    assert s[0x1C0603].kind == "abs" and s[0x1C0603].in_window()
    assert s[0x1C0605].address() == 0x9354E and s[0x1C0605].in_window()


def test_loads_are_not_stores() -> None:
    stores = c.census(c.parse_listing(LISTING))
    assert 0x1C061C not in {s.pc for s in stores}


def test_const_base_resolves_and_window_check_follows_it() -> None:
    s = _by_pc(c.census(c.parse_listing(LISTING)))
    assert s[0x1C060E].kind == "const" and s[0x1C060E].address() == 0x92426 + 0x13
    assert not s[0x1C060E].in_window()
    assert s[0x1C0613].address() == 0x93504 and s[0x1C0613].in_window()


def test_memory_loaded_base_reports_its_source_word() -> None:
    s = _by_pc(c.census(c.parse_listing(LISTING)))
    assert s[0x1C0609].kind == "mem" and s[0x1C0609].value == 0x93DEC
    assert s[0x1C0609].address() is None


def test_flow_change_drops_register_knowledge_and_copy_is_reg() -> None:
    s = _by_pc(c.census(c.parse_listing(LISTING)))
    assert s[0x1C0616].kind == "unknown"  # `rts` cleared the definitions
    assert s[0x1C061A].kind == "reg"  # `i1=i3` copy


def test_summary_counts_and_lists_sources() -> None:
    summary = c.summarize(c.census(c.parse_listing(LISTING)))
    assert summary["stores"] == 7
    assert summary["mem_source_words"] == ["0x93dec"]
    assert len(summary["window_hits"]) == 3  # 0x93590, 0x9354e, 0x93504
