"""Merge `organ_level_census.py` JSON lines (one row per program, note, velocity) into one file.

    python tools/organ_level_collect.py OUT.json ROWS.jsonl [ROWS.jsonl ...] [--column COL]

The output holds the rows without the per-variant native columns we do not report (kept: entry,
engine, note, velocity, lane, host_dac, chain_nofx, def, the deltas) and a summary of one delta
column (default `chain_nofx_swell_minus_dac`, dB native minus LLE with the boot swell word removed):
n, mean, min, max and the spread, over the rows that sounded in the LLE, plus the velocity check
(`velocity_spread_db`: the largest lane and native difference between two velocities of the same
program and note). Rows whose LLE lane is silent are listed under `silent`, not averaged.

Provenance: EMPIRICAL (a reduction of measured rows, no constant from the firmware).
"""

from __future__ import annotations

import json
import statistics
import sys
from pathlib import Path

KEEP = ("entry", "engine", "note", "velocity", "lane", "host_dac", "chain_nofx", "def", "proc_nofx")
DEFAULT_COLUMN = "chain_nofx_swell_minus_dac"


def read_rows(paths: list[Path]) -> list[dict]:
    """Rows of the JSON-lines files; a line that is not a row (blank, or part of the multiline
    summary the census prints after its rows) is skipped."""
    rows = []
    for p in paths:
        for line in p.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line.startswith("{"):
                continue
            if line == "{":
                continue  # the opening line of the indented multiline summary
            row = json.loads(line)  # a truncated row raises instead of vanishing
            if "entry" in row and "note" in row:
                rows.append(row)
    return rows


def velocity_spread(rows: list[dict]) -> dict:
    """Largest lane and native difference (dB) between two velocities of one program and note."""
    groups: dict[tuple, list[dict]] = {}
    for r in rows:
        groups.setdefault((r["entry"], r["note"]), []).append(r)
    out = {"lane": 0.0, "chain_nofx": 0.0, "pairs": 0}
    for g in groups.values():
        if len({r["velocity"] for r in g}) < 2:
            continue
        out["pairs"] += 1
        for col in ("lane", "chain_nofx"):
            per_v: dict[int, list[float]] = {}
            for r in g:
                if r.get(col) is not None:
                    per_v.setdefault(r["velocity"], []).append(r[col])
            means = [statistics.fmean(v) for v in per_v.values()]  # one value per velocity
            if len(means) > 1:
                out[col] = max(out[col], max(means) - min(means))
    return out


def summarize(rows: list[dict], column: str = DEFAULT_COLUMN) -> dict:
    """n, mean, median, min, max of `column` over the sounding rows; silent rows are listed."""
    vals = [r[column] for r in rows if r.get(column) is not None and r.get("lane") is not None]
    # silence is a property of the LLE lane, not of the selected column (an optional column such as
    # `proc_nofx_swell_minus_dac` can be missing on a row whose lane sounds)
    silent = sorted({r["entry"] for r in rows if r.get("lane") is None})
    stats = (
        {
            "n": len(vals),
            "mean": statistics.fmean(vals),
            "median": statistics.median(vals),
            "min": min(vals),
            "max": max(vals),
        }
        if vals
        else {"n": 0}
    )
    # sounding rows that lack the selected (optional) column: not silent, not averaged
    missing = sorted(
        {r["entry"] for r in rows if r.get("lane") is not None and r.get(column) is None}
    )
    return {
        "column": column,
        **stats,
        "silent": silent,
        "missing_column": missing,
        "missing_column_rows": sum(
            1 for r in rows if r.get("lane") is not None and r.get(column) is None
        ),
        "velocity_spread_db": velocity_spread(rows),
    }


def collect(paths: list[Path], column: str = DEFAULT_COLUMN) -> dict:
    """The merged document: reduced rows and the summary of `column`."""
    rows = read_rows(paths)
    reduced = [{**{k: r.get(k) for k in KEEP}, column: r.get(column)} for r in rows]
    return {"rows": reduced, "summary": summarize(rows, column)}


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    column = DEFAULT_COLUMN
    if "--column" in args:
        i = args.index("--column")
        column = args[i + 1]
        del args[i : i + 2]
    if len(args) < 2:
        print(__doc__)
        return 2
    doc = collect([Path(p) for p in args[1:]], column)
    Path(args[0]).write_text(json.dumps(doc, indent=1), encoding="utf-8")
    print(json.dumps(doc["summary"], indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
