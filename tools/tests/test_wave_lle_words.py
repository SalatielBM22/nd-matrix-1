"""Tests for the LLE P-block extractor and the committed capture (no firmware needed)."""

from __future__ import annotations

import csv
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import wave_lle_words as w  # noqa: E402


def test_last_store_wins_and_foreign_lines_are_skipped() -> None:
    got = w.last_words(["0 0xc167a 0x1", "junk", "5 0xc167a 0x2", "6 0xc167b 0x3"])
    assert got == {0xC167A: 2, 0xC167B: 3}


def test_slot_words_use_the_150_word_stride_and_keep_only_the_listed_indices() -> None:
    stores = {w.P_ORIGIN - 32: 7, w.P_ORIGIN + 16: 8, w.P_ORIGIN + 40: 9}
    assert w.slot_words(stores, 0) == {-32: 7, 16: 8}
    stores = {w.P_ORIGIN + 2 * w.P_SLOT_WORDS - 32: 5}
    assert w.slot_words(stores, 2) == {-32: 5}
    assert w.slot_words(stores, 0) == {}


def test_csv_rows_name_the_slot_of_the_layer() -> None:
    assert w.csv_rows("P", "b", "wavetable", 1, {16: 0x3E800000}) == [
        "P,b,2,wavetable,1,16,0x3e800000"
    ]


def test_a_program_label_with_a_comma_stays_one_field() -> None:
    (row,) = w.csv_rows("Lead, Pad", "a", "wavetable", 0, {16: 1})
    assert next(csv.reader([row]))[0] == "Lead, Pad"
    assert len(next(csv.reader([row]))) == 7
