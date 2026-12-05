"""Unit tests for arm_vox_tone (synthetic image, no firmware)."""

from __future__ import annotations

import struct

import arm_vox_tone as t


def _image() -> bytearray:
    return bytearray(0x400)


def _put(img: bytearray, addr: int, val: int) -> None:
    struct.pack_into("<I", img, addr - t.LOAD_BASE, val)


def _ldr(rd: int, pc: int, target: int) -> int:
    return 0xE59F0000 | (rd << 12) | (target - (pc + 8))


def test_decode_reads_literals_and_mov_zero() -> None:
    img = _image()
    base = t.LOAD_BASE + 0x100
    pool = t.LOAD_BASE + 0x200
    _put(img, pool, 0x3F2AB3DD)
    _put(img, pool + 4, 0x3E80500D)
    _put(img, pool + 8, 0x5559EE)
    _put(img, base, _ldr(2, base, pool))
    _put(img, base + 4, _ldr(3, base + 4, pool + 4))
    _put(img, base + 8, _ldr(1, base + 8, pool + 8))
    assert t.decode_case(bytes(img), base) == {"r2": 0x3F2AB3DD, "r3": 0x3E80500D, "r1": 0x5559EE}
    _put(img, base + 4, 0xE3A02000)  # mov r2, #0
    assert t.decode_case(bytes(img), base)["r2"] == 0


def test_targets_follow_the_case_table() -> None:
    img = _image()
    pool = t.LOAD_BASE + 0x300
    _put(img, pool, 0x3E80500D)
    for v in range(t.CASES):
        case = t.LOAD_BASE + 0x40 + 12 * v
        _put(img, case, 0xE3A02000)  # mov r2, #0
        _put(img, case + 4, _ldr(3, case + 4, pool))
        _put(img, case + 8, 0xE3A01000 | (v + 1))  # mov r1, #v+1
    # the table lives at 0xC0228E58 in the real image; use a window big enough for it
    big = bytearray(0x228E58 + 4 * t.CASES + 0x100)
    big[: len(img)] = img
    for v in range(t.CASES):
        _put(big, t.TONE_TABLE + 4 * v, t.LOAD_BASE + 0x40 + 12 * v)
    got = t.tone_targets(bytes(big))
    assert len(got) == 9
    assert got[0] == (1 / t.FIXED_ONE, t.as_float(0x3E80500D))
    assert got[8][0] == 9 / t.FIXED_ONE


def test_as_float_is_ieee() -> None:
    assert t.as_float(0x3F800000) == 1.0


def test_mov_rotated_immediate_decodes_one_in_23_bit_fixed_point() -> None:
    img = _image()
    base = t.LOAD_BASE + 0x100
    _put(img, base, 0xE3A01502)  # mov r1, #0x800000 (imm8 2 ror 10)
    _put(img, base + 4, 0xE3A02000)
    _put(img, base + 8, 0xE3A03000)
    assert t.decode_case(bytes(img), base)["r1"] == 0x800000
