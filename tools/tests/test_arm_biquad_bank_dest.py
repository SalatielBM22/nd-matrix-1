"""`tools/arm_biquad_bank_dest.py`: record decoding with a fake memory (no firmware)."""

import arm_biquad_bank_dest as t
import pytest


def memory(records_by_base: dict[int, list[tuple[int, int]]]) -> dict[int, int]:
    mem = {}
    for base, records in records_by_base.items():
        for i, (target, address) in enumerate(records):
            mem[base + i * t.RECORD_BYTES] = target
            mem[base + i * t.RECORD_BYTES + 4] = address
    return mem


def records(offset: int) -> list[tuple[int, int]]:
    row = [(3, 0x28AC7338), (4, 0x282C7338), (5, 0x28AC7338)]
    return [(tg, a + 0xC18 * obj + offset) for obj in range(t.OBJECTS) for tg, a in row]


def test_dm_word_takes_the_core_from_the_address_window():
    assert t.dm_word(0x282C7338) == (1, 0xB1CCE)
    assert t.dm_word(0x28AC7338) == (2, 0xB1CCE)
    with pytest.raises(ValueError):
        t.dm_word(0x20000000)


def test_destinations_name_the_three_cores_of_each_object():
    mem = memory({t.TABLES[0]: records(0), t.TABLES[1]: records(129 * 4)})
    got = t.destinations(mem.__getitem__)
    assert len(got) == 2 * t.OBJECTS * t.CORES_PER_OBJECT
    assert [(d.chip, d.core) for d in got[:3]] == [("PNO", 2), ("ORG", 1), ("ORG", 2)]
    assert {d.chip for d in got} == {"PNO", "ORG"}
    first, second = got[0], got[t.OBJECTS * t.CORES_PER_OBJECT]
    assert (first.table, first.dm, second.table, second.dm) == (0, 0xB1CCE, 1, 0xB1CCE + 129)
    assert got[3].dm - got[0].dm == 6 * 129
