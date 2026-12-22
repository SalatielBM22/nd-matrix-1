"""Tests for tools/arm_rotor_stop.py on a synthetic image."""

from __future__ import annotations

import struct

import arm_rotor_stop as ars


def _image() -> bytes:
    """Six names behind a pointer table and a pair table, at base 0."""
    img = bytearray(0x200)
    for i in range(ars.POSITIONS):
        name = f"P{i}".encode() + b"\0"
        img[0x100 + 8 * i : 0x100 + 8 * i + len(name)] = name
        struct.pack_into("<I", img, 4 * i, 0x100 + 8 * i)
        struct.pack_into("<2I", img, 0x40 + 8 * i, 10 + i, 20 + i)
    return bytes(img)


def test_names_follow_the_pointer_table() -> None:
    assert ars.names(_image(), base=0, table=0) == [f"P{i}" for i in range(6)]


def test_angles_are_horn_rotor_pairs() -> None:
    assert ars.angles(_image(), base=0, table=0x40) == [(10 + i, 20 + i) for i in range(6)]


def test_offset_is_signed_and_a_turn_is_128_units() -> None:
    assert ars.offset_degrees(72, 56) == 45.0
    assert ars.offset_degrees(40, 56) == -45.0
    assert ars.offset_degrees(120, 56) == 180.0
    assert ars.offset_degrees(8, 56) == -135.0
