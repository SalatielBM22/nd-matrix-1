#!/usr/bin/env python3
"""Slopes and gap decomposition of the `lle_layer_slopes.py` sweep: one CSV row per program.

    python tools/lle_layer_slopes_report.py --work W --out docs/research/data/lle-layer-slopes.csv

All values are held-window RMS in dBFS. `lane` is the chip tap (SMP stand-in or SY output), `host`
the FX output words, `native` the core render; the DAC doubles the host words (`DAC_DB`, VERIFIED:
`word = fix(clip(2 x, 0.999))`, `piano-receiver-scale.md` s1), so `host + DAC_DB` is the LLE at the
codec.

Columns:

- `*_level_slope`: dB per dB of the firmware law `40 log10(v / 127)` over v = 127, 90, 64, 40.
- `*_vel_slope`: dB per velocity step over 40, 70, 100, 127.
- `gap_census`: `native - lane`, program as stored (the census number).
- `tap_part`: `host + DAC - lane`, stored: what lies between the lane tap and the codec.
- `fader_db`, `copy_db`: parts of `tap_part`: the layer's `(v / 127)^2`, and the other piano
  layer's fader acting on the harness's copy of this layer (`lle-layer-gain-slopes.md` s3).
- `chain_db`: `tap_part - fader_db - copy_db`: FX units, master word and DAC.
- `rest_stored`: `native - host - DAC`, stored.
- `resid_iso`, `resid_fxoff`: the same with the layer isolated at 127, without and with FX off.

`gap_census = tap_part + rest_stored`. Provenance: EMPIRICAL (arithmetic on one run per variant).
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import statistics
import sys
from pathlib import Path

#: VERIFIED: DAC word = fix(clip(2 x, 0.999)), so the codec is +6.02 dB over the host words.
DAC_DB = 20 * math.log10(2)
LEVELS = (127, 90, 64, 40)
VELOCITY_VARIANTS = ((40, "V40"), (70, "V70"), (100, "L127"), (127, "V127"))
SIDES = ("lane", "host", "native", "native_si")


def law_db(level: int) -> float:
    """The firmware layer fader `(v / 127)^2` in dB."""
    return 40 * math.log10(level / 127)


def slope(points: list[tuple[float, float | None]]) -> float | None:
    """Least-squares slope over the points that have a value (at least two)."""
    have = [(x, y) for x, y in points if y is not None]
    if len(have) < 2:
        return None
    xs, ys = zip(*have, strict=True)
    return statistics.linear_regression(xs, ys).slope


def _diff(a: float | None, b: float | None) -> float | None:
    return None if a is None or b is None else a - b


def row_of(rec: dict) -> dict:
    var = rec["variants"]

    def val(name: str, side: str) -> float | None:
        return var.get(name, {}).get(side)

    out: dict = {
        "entry": rec["entry"],
        "scenario": rec["scenario"],
        "layer": rec["layer"],
        "level_a": rec["level_a"],
        "level_b": rec["level_b"],
        "enabled_b": int(rec["enabled_b"]),
        "reverb_global": rec.get("reverb_global"),
        "fx_on": "+".join(k for k, on in rec["fx"].items() if on) or "off",
    }
    out.update({k: rec.get(k) for k in ("piano_file", "dyn_comp", "unison", "touch")})
    for name in var:
        for side in SIDES:
            if val(name, side) is not None:
                out[f"{name}_{side}"] = val(name, side)
    for side in SIDES:
        out[f"{side}_level_slope"] = slope([(law_db(v), val(f"L{v}", side)) for v in LEVELS])
        out[f"{side}_vel_slope"] = slope([(v, val(n, side)) for v, n in VELOCITY_VARIANTS])
    host = val("stored", "host")
    host_dac = None if host is None else host + DAC_DB
    lane = val("stored", "lane")
    out["gap_census"] = _diff(val("stored", "native"), lane)
    out["tap_part"] = _diff(host_dac, lane)
    out["rest_stored"] = _diff(val("stored", "native"), host_dac)
    out["gap_census_si"] = _diff(val("stored", "native_si"), lane)
    own = rec["level_b" if rec["layer"].endswith("_b") else "level_a"]
    other = rec["level_a" if rec["layer"].endswith("_b") else "level_b"]
    out["fader_db"] = law_db(own) if own else None
    out["copy_db"] = (
        20 * math.log10(1 + (other / own) ** 2)
        if own and rec["scenario"] == "smp-key"
        else 0.0
        if own
        else None
    )
    if out["tap_part"] is not None and own:
        out["chain_db"] = out["tap_part"] - out["fader_db"] - out["copy_db"]
    for key, name in (("resid_iso", "L127"), ("resid_fxoff", "fxoff")):
        h = val(name, "host")
        out[key] = None if h is None else _diff(val(name, "native"), h + DAC_DB)
    if rec.get("reverb_global"):
        # the harness's FX word stays 1.0 for both layers: the host fader parts and the
        # isolated residual would read a level that was never applied
        out.update(dict.fromkeys(("fader_db", "copy_db", "chain_db", "resid_iso", "resid_fxoff")))
    return out


def rounded(row: dict) -> dict:
    return {
        k: round(v, 3 if k.endswith("slope") else 2) if isinstance(v, float) else v
        for k, v in row.items()
    }


def columns(rows: list[dict]) -> list[str]:
    seen: dict[str, None] = {}
    for r in rows:
        seen.update(dict.fromkeys(r))
    return list(seen)


def stats(rows: list[dict], key: str) -> str:
    vals = sorted(r[key] for r in rows if r.get(key) is not None)
    if not vals:
        return f"{key}: none"
    q = statistics.quantiles(vals, n=4) if len(vals) > 3 else [vals[0]] * 3
    return (
        f"{key}: n={len(vals)} median={statistics.median(vals):.3f} "
        f"q1={q[0]:.3f} q3={q[2]:.3f} min={vals[0]:.3f} max={vals[-1]:.3f}"
    )


SUMMARY = (
    "gap_census",
    "gap_census_si",
    "tap_part",
    "fader_db",
    "copy_db",
    "chain_db",
    "rest_stored",
    "resid_iso",
    "resid_fxoff",
    *(f"{s}_level_slope" for s in SIDES),
    *(f"{s}_vel_slope" for s in SIDES),
)


def summary(rows: list[dict]) -> str:
    """Stats per scenario and Reverb GLOBAL state (the latter is where the LLE host goes blind)."""
    out = []
    for scenario, glob in sorted({(r["scenario"], r.get("reverb_global") or 0) for r in rows}):
        group = [
            r for r in rows if (r["scenario"], r.get("reverb_global") or 0) == (scenario, glob)
        ]
        out.append(f"## {scenario}, reverb_global={glob} ({len(group)} programs)")
        out.extend(stats(group, k) for k in SUMMARY)
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)
    records = [json.loads(p.read_text()) for p in sorted(ns.work.glob("*.json"))]
    for r in [r for r in records if r["layer"] == "piano_b"]:
        print(
            f"{r['entry']}: left out, saved piano B result (LLE measures layer A)", file=sys.stderr
        )
        records.remove(r)
    rows = sorted((row_of(r) for r in records), key=lambda r: (r["scenario"], r["entry"]))
    if not rows:
        print(f"{ns.work}: no results", file=sys.stderr)
        return 1
    ns.out.parent.mkdir(parents=True, exist_ok=True)
    with ns.out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=columns(rows), lineterminator="\n")
        w.writeheader()
        w.writerows(rounded(r) for r in rows)
    print(summary(rows))
    print(f"{ns.out}: {len(rows)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
