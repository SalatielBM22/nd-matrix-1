"""Tests for tools/template_synth.py (arpeggiator-off edits of a synth program)."""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import template_synth as ts  # noqa: E402


def program() -> dict:
    return {
        "synth": {
            "layer_a": {"enabled": True, "arp_enabled": True, "pattern": {"enabled": False}},
            "layer_b": {"enabled": True, "arp_enabled": False, "pattern": {"enabled": False}},
            "layer_c": {"arp_enabled": True, "pattern": {"enabled": True}},
            "layer_d": {"enabled": False},
            "other": {"arp_enabled": True},
        }
    }


def test_arp_off_edits_name_only_enabled_arps_and_patterns_of_layers():
    edits = ts.arp_off_edits(program())
    assert edits == {
        "synth.layer_a.arp_enabled": False,
        "synth.layer_c.arp_enabled": False,
        "synth.layer_c.pattern.enabled": False,
    }


def test_arp_off_edits_apply_with_the_emu_vs_hw_path_syntax():
    import emu_vs_hw

    doc = program()
    emu_vs_hw.apply_edits(doc, ts.arp_off_edits(doc))
    assert not doc["synth"]["layer_a"]["arp_enabled"]
    assert not doc["synth"]["layer_c"]["pattern"]["enabled"]
    assert ts.arp_off_edits(doc) == {}


def test_a_program_without_a_synth_section_has_no_edits():
    assert ts.arp_off_edits({}) == {}
