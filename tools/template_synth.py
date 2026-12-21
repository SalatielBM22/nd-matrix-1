#!/usr/bin/env python3
"""Synth side of the template transcription: the clip's program with its arpeggiator off.

A template is one key played alone. A synth program may arpeggiate or run a step pattern, so a
single held key would render a repeating or gated figure instead of the plain voice. This module
extracts the program from the backup, switches off ``arp_enabled`` and ``pattern.enabled`` on
every synth layer and writes the edited ``.ns4p``. Layers, splits and zones stay as stored: each
key is rendered through the whole program, so a layered or split program yields one template per
key that already holds every layer sounding at that key.

``python tools/template_transcribe.py templates ...`` calls it; see
``docs/research/synth-template-transcription.md``.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import emu_vs_hw


def arp_off_edits(doc: dict[str, Any]) -> dict[str, Any]:
    """Dotted-path edits that switch off every enabled arpeggiator and step pattern."""
    edits: dict[str, Any] = {}
    for name, layer in doc.get("synth", {}).items():
        if not name.startswith("layer_") or not isinstance(layer, dict):
            continue
        if layer.get("arp_enabled"):
            edits[f"synth.{name}.arp_enabled"] = False
        if isinstance(layer.get("pattern"), dict) and layer["pattern"].get("enabled"):
            edits[f"synth.{name}.pattern.enabled"] = False
    return edits


def program_without_arp(ns4: str, entry: str, backup: str, work: Path) -> tuple[Path, list[str]]:
    """The rebuilt ``.ns4p`` and the edited paths (the original when nothing is arpeggiated)."""
    exe = str(Path(ns4).resolve())
    work.mkdir(parents=True, exist_ok=True)
    src, js, out = work / "orig.ns4p", work / "noarp.json", work / "noarp.ns4p"
    emu_vs_hw.run([exe, "backup", backup, "--extract", entry, str(src)])
    emu_vs_hw.run([exe, "convert", str(src), "--to-json", str(js)])
    doc = json.loads(js.read_text(encoding="utf-8"))
    edits = arp_off_edits(doc)
    if not edits:
        return src, []
    emu_vs_hw.apply_edits(doc, edits)
    js.write_text(json.dumps(doc), encoding="utf-8")
    emu_vs_hw.run([exe, "convert", str(js), "--to-ns4p", str(out)])
    return out, sorted(edits)
