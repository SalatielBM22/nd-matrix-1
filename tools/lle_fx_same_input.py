#!/usr/bin/env python3
"""Same signal into both FX chains: the oracle's effects-off audio through the native racks.

    uv run python tools/lle_fx_same_input.py --work W --out-dir O \
        --exe target/release/fx_same_input --csv docs/research/data/fx-same-input.csv

`W` is a `lle_full_census.py` work directory. `fx_same_input` writes what the native rack and mix
of each one-source program make of the oracle's effects-off audio, at the oracle's scale. Each row
compares that with the oracle's effects-on audio (`gap_*`, native minus oracle), and gives what
the effects change on each side (`oracle_*` and `native_*`, effects on minus the shared input).
"""

from __future__ import annotations

import argparse
import csv
import json
import statistics
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import lle_census_audio as au
import lle_census_metrics as cm
import lle_full_census as fc

GAPS = ("level", "colour", "tail", "width")
FIELDS = (
    ["slug", "engines", "fx", "score", "cause"]
    + [f"gap_{m}" for m in GAPS]
    + [f"{side}_{m}" for side in ("oracle", "native") for m in GAPS]
)


def row_gaps(native: dict, wet: dict, dry: dict) -> dict[str, str]:
    """The columns of one program from the three measurements."""
    gap = au.compare(native, wet)
    out = {f"gap_{m}": cm.fmt(gap[m]) for m in GAPS}
    for side, sound in (("oracle", wet), ("native", native)):
        change = au.compare(sound, dry)
        out.update({f"{side}_{m}": cm.fmt(change[m]) for m in GAPS})
    score, cause = cm.excess({m: gap[m] for m in cm.LIMITS})
    out.update(score=f"{score:.2f}", cause=cause if score > 1.0 else "")
    return out


def measure(work: Path, out_dir: Path) -> list[dict]:
    """One row per rendered program with a sounding oracle, worst first."""
    rows = []
    for line in (out_dir / "index.jsonl").read_text().splitlines():
        row = json.loads(line)
        if "error" in row:
            print(f"skipped {row['slug']}: {row['error']}", file=sys.stderr)
            continue
        slug = row["slug"]
        sides = [out_dir / f"{slug}.wav"]
        sides += [fc.paths(work, slug, v)[0] for v in ("wet", "dry")]
        if not all(p.exists() for p in sides):
            continue
        native, wet, dry = (au.measure(au.read_wav(p)) for p in sides)
        if au.silent(wet) or au.silent(dry):
            continue
        rows.append(
            {"slug": slug, "engines": "+".join(row["engines"]), "fx": row["fx"]}
            | row_gaps(native, wet, dry)
        )
    return sorted(rows, key=lambda r: (-float(r["score"]), r["slug"]))


def split(ns: argparse.Namespace) -> None:
    """A work directory with one effect per variant of each `--split` program, oracle rendered."""
    exe = [str(ns.exe), "--work", str(ns.work), "--out", str(ns.split_dir)]
    subprocess.run([*exe, "--split", ns.split], check=True)
    rows = fc.load_index(ns.split_dir)
    todo = [r for r in rows if not fc.done(ns.split_dir, r["slug"], "wet")]
    with ThreadPoolExecutor(ns.jobs) as pool:

        def run(row: dict) -> dict:
            return fc.run_oracle(ns.split_dir, ns.lle_dir, ns.oracle_exe, row, "wet")

        list(pool.map(run, todo))


def summary(rows: list[dict]) -> list[str]:
    """Markdown table: median gaps and programs over a limit, per engine and in all."""
    groups = {"all": rows} if rows else {}
    for r in rows:
        groups.setdefault(r["engines"], []).append(r)
    lines = [
        "| engine | programs | within limits | level dB | colour dB | tail dB | width dB |",
        "|---|---:|---:|---:|---:|---:|---:|",
    ]
    for name, group in groups.items():
        cells = [cm.fmt(statistics.median(float(r[f"gap_{m}"]) for r in group)) for m in GAPS]
        within = sum(float(r["score"]) <= 1.0 for r in group)
        lines.append(f"| {name} | {len(group)} | {within} | " + " | ".join(cells) + " |")
    return lines


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--out-dir", type=Path, required=True)
    ap.add_argument("--exe", type=Path, help="fx_same_input binary; without it, only measure")
    ap.add_argument("--csv", type=Path, required=True)
    ap.add_argument("--fx-on", help="FirmwareFx switches to turn on, comma separated")
    ap.add_argument("--split", help="slugs, comma separated: one variant per effect kind")
    ap.add_argument("--split-dir", type=Path, help="work directory of the variants")
    ap.add_argument("--lle-dir", type=Path, help="oracle image directory, for --split")
    ap.add_argument("--oracle-exe", type=Path, help="lle_engine_run binary, for --split")
    ap.add_argument("--jobs", type=int, default=4)
    ns = ap.parse_args(argv)
    if ns.split:
        split(ns)
        ns.work = ns.split_dir
    if ns.exe:
        cmd = [str(ns.exe), "--work", str(ns.work), "--out", str(ns.out_dir)]
        cmd += ["--fx-on", ns.fx_on] if ns.fx_on else []
        subprocess.run(cmd, check=True)
    rows = measure(ns.work, ns.out_dir)
    ns.csv.parent.mkdir(parents=True, exist_ok=True)
    with ns.csv.open("w", newline="") as f:
        w = csv.DictWriter(f, FIELDS, lineterminator="\n")
        w.writeheader()
        w.writerows(rows)
    print("\n".join(summary(rows)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
