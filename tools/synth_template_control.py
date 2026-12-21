#!/usr/bin/env python3
"""In-domain control of the synth template transcription.

The confirmed notes of a clip are replayed through the emulator as keys (the program with its
arpeggiator off, as for the templates) and the audio is transcribed with the clip's templates.
The keys are known, so the score is the accuracy of the method when the voice matches:

* ``same_voice``: rendered with the engine flags the templates were built with. This is the
  ceiling, and it is circular on purpose (the dictionary is the thing that made the audio);
* ``other_voice``: rendered with the legacy synth chain. A different emulator voice stands in for
  hardware: the gap between the two rows is what a voice mismatch costs, with no hardware error
  or label noise in it.

Used by ``tools/synth_template_eval.py control``; results in
``docs/research/synth-template-transcription.md``.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any, Sequence

import emu_vs_hw
import note_onset_eval as ne
import template_transcribe as tt

RENDER_FLAGS = ["--synth-chain", "strip", "--synth-p", "table"]
OTHER_VOICE_FLAGS = ["--synth-chain", "legacy"]


def known_keys(
    truth: Sequence[dict[str, Any]], key_offset: int, lo: int, hi: int
) -> list[dict[str, Any]]:
    """The confirmed notes as pressed keys (sounding pitch minus the octave shift), in range."""
    out = [{**e, "midi": e["midi"] - key_offset, "velocity": tt.VELOCITY} for e in truth]
    return [e for e in out if lo <= e["midi"] <= hi]


def render_control(
    ns4: str,
    entry: str,
    backup: str,
    program: Path,
    keys: Sequence[dict[str, Any]],
    wav: Path,
    flags: Sequence[str],
) -> None:
    doc = wav.with_suffix(".json")
    doc.write_text(json.dumps({"source": "control", "events": list(keys), "pedal": []}))
    cmd = emu_vs_hw.render_cmd(
        ns4, entry, backup, doc, wav, tt.VELOCITY, [*flags, "--program-file", str(program)]
    )
    subprocess.run(cmd, check=True, capture_output=True)


def run(
    spec: dict[str, Any], workdir: Path, ns4: str, backup: str
) -> dict[str, Any]:  # pragma: no cover
    import template_synth

    data = Path(__file__).resolve().parents[1] / "docs" / "research" / "data"
    out: dict[str, Any] = {}
    for clip in spec["clips"]:
        tdir = workdir / ("t_" + clip["id"])
        tpl = tdir / "w.npz"
        w, lo = tt.load_templates(tpl)
        cfg, rate = tt.load_config(tpl), tt.load_rate(tpl)
        doc = json.loads((data / clip["truth"]).read_text(encoding="utf-8"))
        truth = ne.window(doc["events"], clip["at_s"], clip["duration_s"])
        keys = known_keys(truth, clip["key_offset"], cfg.lo, cfg.hi)
        prog, _ = template_synth.program_without_arp(ns4, clip["entry"], backup, tdir)
        row: dict[str, Any] = {"n_keys": len(keys)}
        for label, flags in (("same_voice", RENDER_FLAGS), ("other_voice", OTHER_VOICE_FLAGS)):
            wav = tdir / f"control_{label}.wav"
            render_control(ns4, clip["entry"], backup, prog, keys, wav, flags)
            sr, x = emu_vs_hw.read_mono(wav)
            est = tt.transcribe(tt.resample(x, sr, rate), rate, w, lo, cfg)["events"]
            sounding = [{**e, "midi": e["midi"] + clip["key_offset"]} for e in est]
            row[label] = ne.score(
                [{**k, "midi": k["midi"] + clip["key_offset"]} for k in keys], sounding
            )
        out[clip["id"]] = row
    return out
