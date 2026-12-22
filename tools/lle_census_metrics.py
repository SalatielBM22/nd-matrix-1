#!/usr/bin/env python3
"""Turn the renders of `lle_full_census.py` into one ranked CSV (derived numbers only).

    uv run python tools/lle_census_metrics.py measure --work W \
        --out docs/research/data/native-vs-lle-full-sound.csv
    uv run python tools/lle_census_metrics.py report --csv docs/research/data/X.csv [--top 15]

`measure` writes one row per program: the gaps of the effects-on render (`wet_*`), of the
effects-off render (`dry_*`) and the part the effects add (`fx_*`, see
`lle_census_audio.effect_share`). The absolute scale of the oracle host buffer is unknown, so
`level_rel` is the wet level gap minus the median dry level gap of the programs run with the same
oracle configuration (`config`: `fw` or `piano`).

`group` and `score` are a triage rule, not a diagnosis (ASSUMED, thresholds in `LIMITS`): a
program whose dry render is already outside a limit is put on its sources, one that only leaves
the limits with the effects on is put on the effects, and `cause` names the metric furthest out.
"""

from __future__ import annotations

import argparse
import csv
import statistics
import sys
from pathlib import Path

import lle_census_audio as au
import lle_full_census as fc

GAPS = ("level", "colour", "colour9", "low", "mid", "high", "air", "tail", "width")
ABSOLUTE = ("level", "tail", "width")
FIELDS = (
    ["rank", "slug", "engines", "config", "fx", "flags", "status", "group", "cause", "score"]
    + [f"{side}_{m}" for side in ("oracle", "native") for m in ABSOLUTE]
    + ["level_rel"]
    + [f"{prefix}_{m}" for prefix in ("wet", "dry", "fx") for m in GAPS]
)
#: ASSUMED: the gap of each metric that counts as one score unit (dB).
LIMITS = {"level": 3.0, "colour": 4.0, "tail": 10.0, "width": 10.0}


def flags_of(row: dict) -> str:
    keys = ("sample_stand_in", "sample_octave", "piano_one_of_two")
    flags = [k for k in keys if row.get(k)]
    if "piano" in row["engines"] and not fc.piano_only(row):
        flags.append("piano_not_compared")
    if row.get("transpose"):
        flags.append("transpose")
    return " ".join(flags)


def fmt(v: float) -> str:
    return f"{v:.1f}"


def measure_row(work: Path, row: dict) -> dict:
    """The CSV row of one index entry (gaps empty when a side is silent or missing)."""
    out = dict.fromkeys(FIELDS, "")
    out.update(
        slug=row["slug"],
        engines="+".join(row["engines"]),
        config="piano" if fc.piano_only(row) else "fw",
        fx=row.get("fx", ""),
        flags=flags_of(row),
    )
    variants = ("wet", "dry")
    oracle, native = {}, {}
    for v in variants:
        source = "wet" if fc.has_no_effects(row) else v
        if fc.done(work, row["slug"], source):
            oracle[v] = au.measure(au.read_wav(fc.paths(work, row["slug"], source)[0]))
        name = f"{row['slug']}.{fc.native_variant(row, v)}.wav"
        native[v] = au.measure(au.read_wav(work / "native" / name))
    if "wet" not in oracle:
        out["status"] = "oracle_failed"
        return out
    for m in ABSOLUTE:
        out[f"oracle_{m}"] = fmt(oracle["wet"][m])
        out[f"native_{m}"] = fmt(native["wet"][m])
    quiet = (au.silent(oracle["wet"]), au.silent(native["wet"]))
    out["status"] = {
        (True, True): "both_silent",
        (True, False): "oracle_silent",
        (False, True): "native_silent",
        (False, False): "ok",
    }[quiet]
    if out["status"] != "ok":
        return out
    out.update({f"wet_{k}": fmt(v) for k, v in au.compare(native["wet"], oracle["wet"]).items()})
    if "dry" in oracle and not au.silent(oracle["dry"]) and not au.silent(native["dry"]):
        dry = au.compare(native["dry"], oracle["dry"])
        out.update({f"dry_{k}": fmt(v) for k, v in dry.items()})
        share = au.effect_share(native["wet"], native["dry"], oracle["wet"], oracle["dry"])
        out.update({f"fx_{k}": fmt(v) for k, v in share.items()})
    return out


def medians(rows: list[dict]) -> dict[str, float]:
    """Median dry level gap per oracle configuration (the unknown scale of the oracle)."""
    by: dict[str, list[float]] = {}
    for r in rows:
        if r["status"] == "ok" and r["dry_level"] != "":
            by.setdefault(r["config"], []).append(float(r["dry_level"]))
    return {k: statistics.median(v) for k, v in by.items()}


def excess(values: dict[str, float]) -> tuple[float, str]:
    """Largest metric over its limit: the score and the metric's name."""
    ratios = {m: abs(values[m]) / LIMITS[m] for m in LIMITS}
    worst = max(ratios, key=ratios.get)
    return ratios[worst], worst


def classify(row: dict, median: float) -> None:
    """Fills `level_rel`, `score`, `group` and `cause` of one measured row."""
    if row["status"] != "ok":
        row.update(group=row["status"].replace("_", " "), cause="")
        return
    rel = float(row["wet_level"]) - median
    row["level_rel"] = fmt(rel)
    wet = {m: rel if m == "level" else float(row[f"wet_{m}"]) for m in LIMITS}
    score, worst = excess(wet)
    row["score"] = f"{score:.2f}"
    if "sample_octave" in row["flags"].split():
        row.update(group="oracle limit: sample octave", cause="")
        return
    if row["dry_level"] == "":
        row.update(group="no dry pair", cause=worst)
        return
    dry = {m: float(row[f"dry_{m}"]) for m in LIMITS}
    dry["level"] -= median
    dry_score, dry_worst = excess(dry)
    fx_score, fx_worst = excess({m: float(row[f"fx_{m}"]) for m in LIMITS})
    if dry_score > 1.0:
        row.update(group=f"sources: {row['engines']}", cause=dry_worst)
    elif score > 1.0 or fx_score > 1.0:
        row.update(group="effects", cause=fx_worst)
    else:
        row.update(group="within limits", cause="")


def rank(rows: list[dict]) -> list[dict]:
    """Classified rows, worst first; rows without a score go last."""
    med = medians(rows)
    for r in rows:
        classify(r, med.get(r["config"], 0.0))
    rows.sort(key=lambda r: (-float(r["score"] or -1.0), r["slug"]))
    for n, r in enumerate(rows, 1):
        r["rank"] = str(n)
    return rows


def cmd_measure(ns: argparse.Namespace) -> int:
    work = ns.work.resolve()
    rows = []
    for row in fc.load_index(work):
        if "error" in row:
            print(f"skipped {row['entry']}: {row['error']}", file=sys.stderr)
            continue
        rows.append(measure_row(work, row))
    ns.out.parent.mkdir(parents=True, exist_ok=True)
    with ns.out.open("w", newline="") as f:
        w = csv.DictWriter(f, FIELDS, lineterminator="\n")
        w.writeheader()
        w.writerows(rank(rows))
    print(f"{len(rows)} programs written to {ns.out}")
    return 0


def summary(rows: list[dict], key: str) -> list[str]:
    """Markdown table of median gaps per value of `key`."""
    by: dict[str, list[dict]] = {}
    for r in rows:
        by.setdefault(r[key], []).append(r)
    metrics = ("level_rel", "wet_colour", "wet_colour9", "wet_tail", "wet_width")
    lines = [
        f"| {key} | programs | level dB | colour dB | below 9 kHz dB | tail dB | width dB |",
        "|---|---:|---:|---:|---:|---:|---:|",
    ]
    for name, group in sorted(by.items(), key=lambda kv: -len(kv[1])):
        cells = []
        for m in metrics:
            v = [float(r[m]) for r in group if r[m] != ""]
            cells.append(fmt(statistics.median(v)) if v else "")
        lines.append(f"| {name} | {len(group)} | " + " | ".join(cells) + " |")
    return lines


def effect_kinds(fx: str) -> set[str]:
    """Effect kinds of an `fx` cell such as `syn1:dly,rvb pno1:rvb`."""
    return {kind for block in fx.split() for kind in block.split(":")[1].split(",")}


def effect_table(rows: list[dict]) -> list[str]:
    """Median gap the effects add, over the programs whose only effect kind is each one."""
    by: dict[str, list[dict]] = {}
    for r in rows:
        kinds = effect_kinds(r["fx"])
        if len(kinds) == 1 and r["fx_level"] != "":
            by.setdefault(kinds.pop(), []).append(r)
    lines = [
        "| only effect | programs | level dB | colour dB | tail dB | width dB |",
        "|---|---:|---:|---:|---:|---:|",
    ]
    for name, group in sorted(by.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        metrics = ("fx_level", "fx_colour", "fx_tail", "fx_width")
        cells = [fmt(statistics.median(float(r[m]) for r in group)) for m in metrics]
        lines.append(f"| {name} | {len(group)} | " + " | ".join(cells) + " |")
    return lines


def top_table(rows: list[dict], top: int) -> list[str]:
    """Markdown tables of the worst `top` rows of every group."""
    by: dict[str, list[dict]] = {}
    for r in rows:
        by.setdefault(r["group"], []).append(r)
    lines: list[str] = []
    for group, members in sorted(by.items(), key=lambda kv: -len(kv[1])):
        lines += [
            "",
            f"### {group} ({len(members)})",
            "",
            "| rank | program | engines | cause | level | colour | tail | width | effects |",
            "|---:|---|---|---|---:|---:|---:|---:|---|",
        ]
        for r in members[:top]:
            cells = [r[k] for k in ("rank", "slug", "engines", "cause", "level_rel")]
            cells += [r["wet_colour"], r["wet_tail"], r["wet_width"], r["fx"]]
            lines.append("| " + " | ".join(cells) + " |")
    return lines


def cmd_report(ns: argparse.Namespace) -> int:
    with ns.csv.open(newline="") as f:
        rows = list(csv.DictReader(f))
    out = [*summary(rows, "group"), "", *summary(rows, "engines"), "", *effect_table(rows)]
    out += top_table(rows, ns.top)
    print("\n".join(out))
    return 0


def parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("measure", help="renders to ranked CSV")
    m.add_argument("--work", type=Path, required=True)
    m.add_argument("--out", type=Path, required=True)
    m.set_defaults(func=cmd_measure)
    r = sub.add_parser("report", help="CSV to markdown tables")
    r.add_argument("--csv", type=Path, required=True)
    r.add_argument("--top", type=int, default=15)
    r.set_defaults(func=cmd_report)
    return ap


def main(argv: list[str] | None = None) -> int:
    ns = parser().parse_args(argv)
    return ns.func(ns)


if __name__ == "__main__":
    sys.exit(main())
