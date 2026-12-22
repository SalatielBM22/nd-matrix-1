"""Tests of `organ_amp_copies` on synthetic SRAM images (no firmware)."""

import struct

import organ_amp_copies as oc

BYTES = 2 * 0x126000


def image(starts: list[int], shift_one: int = 0) -> bytearray:
    """SRAM image with each routine filled with a pattern at `starts`; one parcel moved."""
    mem = bytearray(BYTES)
    for start, (_, _, _, length) in zip(starts, oc.ROUTINES.values(), strict=True):
        words = list(range(1, length + 1))
        words[3] = (words[3] + shift_one) & 0xFFFF
        mem[2 * start : 2 * (start + length)] = struct.pack(f"<{length}H", *words)
    return mem


def starts(column: int) -> list[int]:
    return [r[column] for r in oc.ROUTINES.values()]


def test_identical_copies_report_no_difference():
    rows = oc.compare(image(starts(0)), image(starts(1)), image(starts(2)))
    assert [name for name, _, _ in rows] == list(oc.ROUTINES)
    assert all(both == [(0, 0), (0, 0)] for _, _, both in rows)


def test_a_changed_parcel_is_reported():
    rows = oc.compare(image(starts(0)), image(starts(1)), image(starts(2), shift_one=1))
    assert all(both == [(0, 1), (0, 1)] for _, _, both in rows)


def test_an_address_moved_by_the_routine_shift_counts_as_relocated():
    s1, _, pno, _ = next(iter(oc.ROUTINES.values()))
    assert oc.differences([10, 20], [10, 20 + pno - s1], pno - s1) == (1, 0)


def test_a_missing_copy_is_not_equal():
    rows = oc.compare(image(starts(0)), image(starts(1)), bytearray(BYTES))
    assert all(other > 0 for _, _, both in rows for _, other in both)
