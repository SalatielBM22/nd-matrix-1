"""Unit tests for tools/arm_keybed_link.py on synthetic ARM code (no firmware bytes)."""

from __future__ import annotations

import struct

import arm_keybed_link as kl
import pytest


NUL = bytes(1)


def words(*w: int) -> bytes:
    return struct.pack(f"<{len(w)}I", *w)


def image(window: tuple[int, int], body: bytes) -> bytes:
    """A flat image that holds `body` at `window[0]`."""
    start = window[0] - kl.LOAD_BASE
    return bytes(start) + body + bytes(0x100)


# mov r2,#0xc8 ; str r2,[r3,#0x20] ; mov r2,#1 ; str r2,[r3,#0x24] ; mov r2,#7 ; str r2,[r3,#8]
# mov r1,#3 ; str r1,[r3,#0xc] ; str r2,[r0,#4] (driver object: must be ignored)
UART_INIT = words(
    0xE3A020C8,
    0xE5832020,
    0xE3A02001,
    0xE5832024,
    0xE3A02007,
    0xE5832008,
    0xE3A01003,
    0xE583100C,
    0xE5802004,
)


def test_register_stores_give_the_divisor_and_the_frame() -> None:
    pytest.importorskip("capstone")
    s = kl.uart_register_stores(image(kl.UART2_INIT, UART_INIT))
    assert (s[kl.DLL], s[kl.DLH], s[kl.FCR], s[kl.LCR]) == (0xC8, 1, 7, 3)
    assert 4 not in s
    assert kl.baud(s) == 31250.0
    assert kl.frame_bits(s[kl.LCR]) == 10


def test_a_literal_pool_constant_is_followed() -> None:
    pytest.importorskip("capstone")
    # ldr r2,[pc,#0] (literal at +8) ; str r2,[r3,#0x30] ; .word 0xE001
    body = words(0xE59F2000, 0xE5832030, 0xE001)
    s = kl.uart_register_stores(image(kl.UART2_INIT, body))
    assert s[0x30] == 0xE001


def test_baud_follows_from_the_divisor_and_the_clock() -> None:
    stores = {kl.DLL: 0xC8, kl.DLH: 1}
    assert kl.baud(stores) == 31250.0
    assert kl.baud(stores, clock_hz=2 * kl.UART_CLOCK_HZ) == 62500.0


def test_frame_bits_for_other_line_controls() -> None:
    assert kl.frame_bits(0x03) == 10
    assert kl.frame_bits(0x1B) == 11  # 8 data, even parity, 1 stop
    assert kl.frame_bits(0x07) == 11  # 8 data, 2 stop


def test_note_on_case_finds_slot_and_release_velocity() -> None:
    pytest.importorskip("capstone")
    # ldr r0,[r5] ; cmp r4,#0 ; ldr r3,[r0] ; ldrb r2,[r5,#0x18] ; bne +0 ;
    # ldr r4,[r3,#4] ; mov r3,#0x40 ; blx r4
    body = words(
        0xE5950000,
        0xE3540000,
        0xE5903000,
        0xE5D52018,
        0x1A000000,
        0xE5934004,
        0xE3A03040,
        0xE12FFF34,
    )
    got = kl.zero_velocity_release(image(kl.NOTE_ON_CASE, body))
    assert got == {"tests_velocity_zero": 1, "note_off_slot": 4, "release_velocity": 0x40}


def test_keyboard_strings_are_found_with_their_load_address() -> None:
    blob = bytes(16) + b"Not Calibrated" + NUL + b"x" + b"Fatar SL" + NUL
    got = kl.keyboard_strings(blob)
    assert got == {"Not Calibrated": kl.LOAD_BASE + 16, "Fatar SL": kl.LOAD_BASE + 16 + 15 + 1}
    assert kl.keyboard_strings(b"Keyboard Errors" + NUL) == {}
    title = bytes(8) + b"Keyboard Error\nNot Calibrated" + NUL
    got = kl.keyboard_strings(title)
    assert got["Keyboard Error"] == kl.LOAD_BASE + 8
    assert got["Not Calibrated"] == kl.LOAD_BASE + 8 + 15
