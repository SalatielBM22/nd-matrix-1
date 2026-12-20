"""Tests for tools/note_coverage.py (interval coverage of reference notes)."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import note_coverage as nc  # noqa: E402


def note(midi, on, off):
    return {"midi": midi, "onset_s": on, "offset_s": off}


REF = [note(41, 0.0, 0.4), note(43, 1.0, 1.4)]


def test_one_long_note_covers_repeated_short_reference_notes():
    ref = [note(40, 0.0, 0.3), note(40, 0.5, 0.8), note(40, 1.0, 1.3)]
    assert nc.coverage(ref, [note(40, 0.0, 1.5)])["covered"] == 3
    assert nc.coverage(ref, [note(40, 0.0, 0.1)])["covered"] == 0


def test_modes_tell_a_wrong_octave_from_a_wrong_key():
    octave_up = [note(53, 0.0, 0.4), note(55, 1.0, 1.4)]
    assert nc.coverage(REF, octave_up, "exact")["fraction"] == 0.0
    assert nc.coverage(REF, octave_up, "pitch_class")["fraction"] == 1.0
    wrong_key = [note(44, 0.0, 0.4), note(46, 1.0, 1.4)]
    assert nc.coverage(REF, wrong_key, "pitch_class")["fraction"] == 0.0
    assert nc.coverage(REF, wrong_key, "any")["fraction"] == 1.0


def test_half_covered_counts_and_less_does_not():
    assert nc.coverage([note(41, 0.0, 1.0)], [note(41, 0.5, 2.0)])["covered"] == 1
    assert nc.coverage([note(41, 0.0, 1.0)], [note(41, 0.6, 2.0)])["covered"] == 0


def test_empty_inputs_and_bad_mode():
    assert nc.coverage([], REF)["fraction"] == 0.0
    assert nc.coverage(REF, [])["covered"] == 0
    with pytest.raises(ValueError):
        nc.coverage(REF, REF, "octave")
