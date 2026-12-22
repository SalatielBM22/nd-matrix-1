"""Pure parts of `tools/synth_knob_words.py` and the committed measurements."""

import csv
import struct
from pathlib import Path

import synth_knob_words as w

DATA = Path(__file__).resolve().parents[2] / "docs/research/data"


def read(name: str) -> list[dict]:
    return list(csv.DictReader((DATA / name).read_text(encoding="utf-8").splitlines()))


def test_index_of_word_reads_the_signed_top_byte() -> None:
    assert w.index_of_word(0x00000000) == 52
    assert w.index_of_word(0xCC000000) == 0
    assert w.index_of_word(0x41000000) == 117


def test_law_and_residual() -> None:
    assert w.law_r(200) == w.R_CLIP
    assert w.semitones_of_r(w.law_r(60), 60) == 0
    rows = [(k, ((k - 52) & 0xFF) << 24, w.law_r(k + 0.25)) for k in range(0, 100, 5)]
    offset, worst = w.law_residuals(rows)
    assert abs(offset - 0.25) < 0.01 and worst < 0.01


def test_oracle_sweep_stays_within_three_cent_of_the_law() -> None:
    rows = read("synth-knob-words-oracle.csv")
    assert len(rows) == 128
    points = []
    for r in rows:
        points.append((int(r["knob"]), int(r["common_word1"], 16), float(r["r"])))
    offset, worst = w.law_residuals(points)
    assert 0.2 < offset < 0.3
    assert worst < 0.03


def test_recall_hands_the_stored_knob_over() -> None:
    rows = read("synth-knob-words-recall.csv")
    assert len(rows) >= 200
    assert all(r["cutoff_knob"] == r["cell_knob"] for r in rows)


def test_parse_knobs_and_recall_rows() -> None:
    cols = "program layer filter_on flt_type cutoff_knob res_knob osc_mode osc_type"
    head = "\t".join((cols + " category wave morph").split())
    knobs = w.parse_knobs(head + "\nA\t0\t1\t2\t40\t0\tAnalog\t0\t0\t2\t0\n")
    rows = w.recall_rows("A", {0: (40 << 16, 1, 2), 1: (0, 0, 0)}, knobs)
    assert len(rows) == 1
    assert rows[0][4] == rows[0][11] == "40"


def test_stage_table_reads_little_endian_words() -> None:
    blob = b"\0\0" + struct.pack("<2I", 0x1253BD, 0x12566E)
    assert w.stage_table(blob, 2, 2) == [0x1253BD, 0x12566E]
