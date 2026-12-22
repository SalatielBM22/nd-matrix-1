"""The word bookkeeping of the real-path Bass probe (no firmware)."""

from __future__ import annotations

import struct

import arm_bass_real_path as rp


def bits(x: float) -> int:
    return struct.unpack("<I", struct.pack("<f", x))[0]


def test_weight_words_keep_the_last_value_of_the_weight_range():
    messages = [
        ("PNO", 0x951FD, bits(0.25)),
        ("PNO", 0x951FD, bits(0.5)),
        ("PNO", rp.G_WORD, bits(0.125)),
        ("PNO", 0x954E6, bits(1.0)),  # voice record, not a weight
        ("ORG", 0x951FD, bits(9.0)),
    ]
    assert rp.weight_words(messages) == {0x951FD: 0.5, rp.G_WORD: 0.125}


def test_changed_counts_missing_and_different_words():
    assert rp.changed({1: 1.0, 2: 2.0}, {1: 1.0, 2: 2.5, 3: 0.0}) == [2, 3]
    assert rp.changed({1: 1.0}, {}) == [1]
    assert rp.changed({}, {}) == []


def test_rows_name_the_record_and_the_words():
    assert rp.record_row(5, 0, "800000000", []) == (
        "model 5 record 0 drawbars 800000000: 0 words change"
    )
    assert rp.item_row(1, 0, [0x951FD]) == "item 1 high key 0: 1 words change 0x951fd"
    assert rp.item_row(0, 62, []) == "item 0 high key 62: 0 words change"


def test_the_parser_defaults_to_a_low_key():
    a = rp.build_parser().parse_args(["code.bin", "sram.bin", "k.snap"])
    assert a.key == 36
