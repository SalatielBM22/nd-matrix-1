#!/usr/bin/env python3
"""Which factory programs a layer A only SY tap cannot hear (bean ns4-ciwx).

A sample voice adds its stereo output to the SY frame at word `rec+0x33` of its voice record
(`DM(0x92433)` for voice 0), and the ARM sets that word to two per synth layer: 0 for layer A,
2 for layer B, 4 for layer C (`docs/research/sample-sy-slots.md`). The default chain tap reads
words 0 and 1 only. This tool lists, from `ns4 inspect --json`, the programs whose enabled sample
layers do not include layer A (their SY ring reads 0) and those that also have B or C sample
layers the tap leaves out.

    python tools/sy_slot_census.py --programs factory_programs/Program --ns4 target/release/ns4

Output: one summary on stdout, numbers and program names only.
"""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

LAYERS = "abc"
SCENE_I_SYNTH_BIT = 4  # `global.scene_1_mask` bits 4..6 = synth layers A..C


def sample_layers(program: dict) -> list[int]:
    """Indices (0 = A, 1 = B, 2 = C) of the scene I synth layers that are enabled, have a level
    above 0 and use the Sample oscillator."""
    mask = program["global"]["scene_1_mask"]
    synth = program["synth"]
    out = []
    for i, name in enumerate(LAYERS):
        layer = synth[f"layer_{name}"]
        on = bool(mask >> (SCENE_I_SYNTH_BIT + i) & 1) and layer["level"] > 0
        if on and layer["osc_mode"] == "Sample":
            out.append(i)
    return out


def frame_word(layer: int) -> int:
    """Frame word the ARM gives a voice of synth layer `layer` (`DM(0x92433)`, VERIFIED for A, B, C
    on Acoustic Guitar, Oo Pad Whl and Bell Strings: 0, 2, 4)."""
    return 2 * layer


def classify(rows: list[dict]) -> dict[str, list[str]]:
    """Groups `{entry, samp}` rows: `blind` (sample layers, none on A), `partial` (A plus B or C),
    `ok` (layer A only)."""
    out: dict[str, list[str]] = {"blind": [], "partial": [], "ok": []}
    for r in rows:
        if not r["samp"]:
            continue
        if 0 not in r["samp"]:
            out["blind"].append(r["entry"])
        elif len(r["samp"]) > 1:
            out["partial"].append(r["entry"])
        else:
            out["ok"].append(r["entry"])
    return out


def inspect(ns4: Path, program: Path) -> dict | None:  # pragma: no cover - needs the binary
    r = subprocess.run(
        [str(ns4), "inspect", str(program), "--json"], capture_output=True, text=True
    )
    try:
        return json.loads(r.stdout)
    except json.JSONDecodeError:
        return None


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the local bank
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--programs", type=Path, required=True)
    ap.add_argument("--ns4", type=Path, required=True)
    ns = ap.parse_args(argv)
    rows = []
    for f in sorted(ns.programs.glob("Bank */*.ns4p")):
        d = inspect(ns.ns4, f)
        if d:
            rows.append({"entry": f"{f.parent.name}/{f.stem}", "samp": sample_layers(d)})
    g = classify(rows)
    print(f"{len(rows)} programs; sample layer in scene I: {sum(len(v) for v in g.values())}")
    for k, v in g.items():
        print(f"{k}: {len(v)}")
        if k != "ok":
            print("  " + "; ".join(v))
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
