#!/usr/bin/env python3
"""Ablation table of `--synth-osc-env-morph` against the ORG core 2 oracle (pitch error, semitones).

Reads the CSV that `tools/synth_osc_env_pitch.py trace` writes (columns `program, layer, t_ms,
oracle_st, model_st, native_fw_st, native_lin_st`): `native_fw_st` is the native render with the
flag on, `native_lin_st` with it off, both against the oracle pitch trace of the same layer.
Prints per layer and aggregated mean absolute error, and the direction (on closer than off).

    uv run python tools/synth_osc_env_ablation.py \
        docs/research/data/synth-osc-env-pitch-traces.csv
"""

from __future__ import annotations

import argparse
import csv
import sys
from pathlib import Path

# Layers whose oracle excursion stays below this many semitones are at the pitch estimator floor
# (synth-osc-env-pitch.md s4): they count in "all rows" but not in "audible".
AUDIBLE_ST = 0.5


def load(path: Path) -> list[dict]:
    """Rows of the trace CSV with the numeric columns as floats."""
    with path.open(encoding="utf-8", newline="") as fh:
        rows = list(csv.DictReader(fh))
    for r in rows:
        for k in ("t_ms", "oracle_st", "model_st", "native_fw_st", "native_lin_st"):
            r[k] = float(r[k])
    return rows


def mean(xs: list[float]) -> float:
    return sum(xs) / len(xs) if xs else 0.0


def per_layer(rows: list[dict]) -> list[dict]:
    """One entry per (program, layer): mean abs error on / off, peak oracle excursion."""
    keys = sorted({(r["program"], r["layer"]) for r in rows})
    out = []
    for prog, layer in keys:
        sel = [r for r in rows if r["program"] == prog and r["layer"] == layer]
        out.append({
            "program": prog,
            "layer": layer,
            "n": len(sel),
            "peak_oracle_st": max(abs(r["oracle_st"]) for r in sel),
            "err_on": mean([abs(r["native_fw_st"] - r["oracle_st"]) for r in sel]),
            "err_off": mean([abs(r["native_lin_st"] - r["oracle_st"]) for r in sel]),
        })  # fmt: skip
    return out


def aggregate(layers: list[dict], audible_only: bool) -> dict:
    """Mean over layers (each layer weighs the same) of the on / off error."""
    sel = [x for x in layers if not audible_only or x["peak_oracle_st"] >= AUDIBLE_ST]
    on, off = mean([x["err_on"] for x in sel]), mean([x["err_off"] for x in sel])
    return {"layers": len(sel), "err_on": on, "err_off": off, "closer": on < off}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("csv", type=Path)
    ap.add_argument(
        "--exclude",
        action="append",
        default=[],
        metavar="PROGRAM:LAYER",
        help="drop a layer whose oracle trace is unusable (estimator failure, silent voice)",
    )
    ns = ap.parse_args(argv)
    if any(":" not in x for x in ns.exclude):
        ap.error("--exclude takes PROGRAM:LAYER")
    skip = {tuple(x.rsplit(":", 1)) for x in ns.exclude}
    layers = [x for x in per_layer(load(ns.csv)) if (x["program"], x["layer"]) not in skip]
    print("program | layer | peak oracle st | err on | err off | on - off")
    for x in layers:
        d = x["err_on"] - x["err_off"]
        print(f"{x['program']} | {x['layer']} | {x['peak_oracle_st']:.2f} | "
              f"{x['err_on']:.3f} | {x['err_off']:.3f} | {d:+.3f}")  # fmt: skip
    for name, flag in (("all layers", False), (f"audible (>= {AUDIBLE_ST} st)", True)):
        a = aggregate(layers, flag)
        print(f"{name}: {a['layers']} layers, err on {a['err_on']:.3f} st, "
              f"err off {a['err_off']:.3f} st, on closer: {a['closer']}")  # fmt: skip
    return 0


if __name__ == "__main__":
    sys.exit(main())
