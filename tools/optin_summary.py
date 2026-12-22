#!/usr/bin/env python3
"""Summarise ``optin_sweep`` JSON lines: one table row per variant.

Usage: ``python tools/optin_summary.py ROWS.jsonl... [--variants FILE]``. A variant listed in
FILE that changed no program still gets a row. ``--compare BEFORE AFTER`` instead compares the
default renders of two builds (their ``hash`` fields).
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
from typing import Any


def load(paths: list[Path]) -> dict[str, dict[str, Any]]:
    """Rows of every file keyed by program entry."""
    rows: dict[str, dict[str, Any]] = {}
    for path in paths:
        for line in path.read_text(encoding="utf-8").splitlines():
            if line:
                row = json.loads(line)
                rows[row["entry"]] = row
    return rows


def delta_db(before: float, after: float) -> float | None:
    """``after`` over ``before`` in dB, ``None`` when either is zero."""
    if before <= 0 or after <= 0:
        return None
    return 20 * math.log10(after / before)


def quantile(values: list[float], q: float) -> float:
    """Nearest-rank quantile of a non-empty list."""
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, int(q * len(ordered)))]


def stats(pairs: list[tuple[str, dict[str, Any], dict[str, Any]]]) -> dict[str, Any]:
    """Aggregates ``(entry, base stats, changed stats)`` of the programs a switch changed."""
    ok = [(e, b, v) for e, b, v in pairs if "panic" not in v]
    rms = [abs(d) for _, b, v in ok if (d := delta_db(b["rms"], v["rms"])) is not None]
    peak = [abs(d) for _, b, v in ok if (d := delta_db(b["peak"], v["peak"])) is not None]
    residual = [v["residual_db"] for _, _, v in ok if v.get("residual_db") is not None]
    return {
        "changed": len(pairs),
        "rms_median": quantile(rms, 0.5) if rms else 0.0,
        "rms_p90": quantile(rms, 0.9) if rms else 0.0,
        "rms_max": max(rms, default=0.0),
        "over_half": sum(x > 0.5 for x in rms),
        "over_one": sum(x > 1.0 for x in rms),
        "peak_max": max(peak, default=0.0),
        "residual_median": quantile(residual, 0.5) if residual else None,
        "new_clip": [e for e, b, v in ok if v["clipped"] > 0 and b["clipped"] == 0],
        "new_silent": [e for e, b, v in ok if v["silent"] and not b["silent"]],
        "bad": [e for e, _, v in pairs if "panic" in v or v.get("nan", 0) or v.get("inf", 0)],
    }


def table(rows: dict[str, dict[str, Any]], names: list[str]) -> str:
    """Markdown table over the variants ``names`` plus any other variant found in the rows."""
    seen = sorted({n for r in rows.values() for n in r["changed"]} - set(names))
    lines = [
        "| Switch | changed | dRMS median / p90 / max (dB) | >0.5 / >1 dB | peak max (dB) "
        "| residual median (dB) | new clip / silent / NaN or panic |",
        "|---|---:|---|---|---:|---:|---|",
    ]
    for name in [*names, *seen]:
        s = stats(
            [(e, r["base"], r["changed"][name]) for e, r in rows.items() if name in r["changed"]]
        )
        res = "-" if s["residual_median"] is None else f"{s['residual_median']:.1f}"
        lines.append(
            f"| `{name}` | {s['changed']} | {s['rms_median']:.2f} / {s['rms_p90']:.2f} / "
            f"{s['rms_max']:.2f} | {s['over_half']} / {s['over_one']} | {s['peak_max']:.2f} | "
            f"{res} | {len(s['new_clip'])} / {len(s['new_silent'])} / {len(s['bad'])} |"
        )
    return "\n".join(lines)


def compare(before: dict[str, dict[str, Any]], after: dict[str, dict[str, Any]]) -> dict[str, Any]:
    """Statistics of the programs whose default render differs between two builds."""
    shared = sorted(set(before) & set(after))
    pairs = [
        (e, before[e]["base"], after[e]["base"])
        for e in shared
        if before[e]["hash"] != after[e]["hash"]
    ]
    return {"programs": len(shared), **stats(pairs), "entries": [e for e, _, _ in pairs]}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("rows", type=Path, nargs="*")
    ap.add_argument("--variants", type=Path)
    ap.add_argument("--compare", type=Path, nargs=2, metavar=("BEFORE", "AFTER"))
    ns = ap.parse_args(argv)
    if ns.compare:
        print(json.dumps(compare(load(ns.compare[:1]), load(ns.compare[1:])), indent=1))
        return 0
    names = []
    if ns.variants:
        for line in ns.variants.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith(("#", "base:")):
                names.append(line.split(":", 1)[0].strip())
    rows = load(ns.rows)
    print(f"programs: {len(rows)}\n")
    print(table(rows, names))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
