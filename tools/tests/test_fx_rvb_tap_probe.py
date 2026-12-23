"""Unit tests for tools/fx_rvb_tap_probe.py."""

import collections
import csv
from pathlib import Path
from types import SimpleNamespace

import fx_rvb_tap_probe as tp


def test_pre_type_is_never_the_type_under_test():
    assert all(tp.pre_type(t) != t for t in range(2, 12))


def test_last_message_to_an_address_wins():
    msgs = [
        SimpleNamespace(core=2, dm_word=5, word2=1),
        SimpleNamespace(core=2, dm_word=5, word2=2),
    ]
    assert tp.last_words(msgs) == {(2, 5): 2}


def test_diff_words_reports_changed_and_missing_addresses():
    assert tp.diff_words({1: 1, 2: 2}, {1: 1, 2: 3, 4: 4}) == {2: (2, 3), 4: (None, 4)}


def test_committed_probe_csv_holds_ten_types_with_three_colours():
    rows = {
        c: tp.read_rows(
            tp.Path(__file__).parents[2] / "docs/research/data/fx-reverb-tapprobe.csv", c
        )
        for c in (0, 1, 2)
    }
    assert all(sorted(r) == list(range(2, 12)) for r in rows.values())


def test_probe_block_has_real_taps_not_the_saturated_harness_block():
    path = tp.Path(__file__).parents[2] / "docs/research/data/fx-reverb-tapprobe.csv"
    block = tp.read_rows(path)
    for words in block.values():
        taps = [words[a] for a in range(tp.TAP_RANGE[0], tp.TAP_RANGE[1])]
        assert 0x80000000 not in taps and 0x7FFFFFFE not in taps


def test_committed_lines_csv_holds_the_tap_block_of_ten_types_with_three_colours():
    path = Path(__file__).resolve().parents[2] / "docs/research/data/fx-reverb-tapprobe-lines.csv"
    with open(path, newline="") as f:
        rows = [r for r in csv.DictReader(f) if 0x94384 <= int(r["dm_word"], 16) <= 0x943AD]
    seen = collections.Counter((int(r["type"]), int(r["color"])) for r in rows)
    assert seen == {(t, c): 41 for t in range(2, 12) for c in range(3)}
