#!/usr/bin/env python3
"""Does the program's layer level turn a chain tap into a host-scale word? (bean ns4-7d2q)

The chain census (`tools/census_tap_gap.py`) gives per tap kind a gap (tap peak in DAC terms
minus the native held-window peak). This tool applies the stored layer level of the program
(`tools/program_expect.py` lines: per layer `gain` at the key and `level` in 0..1) to the tap in
three laws and reports, per tap kind, the median gap and its spread:

* `none`: the tap as it is (the census);
* `lin`: the tap times `sum(gain * level)` of the sounding layers of the tap's engine;
* `sq`: the tap times `sum(gain * level^2)` (the firmware layer word is `(v / 127)^2`, D87).

A tap is host scale when the standard deviation of the gap is under `SPREAD_DB` and the tap
correlates with the native held level (`MIN_CORR`); the 5 / 95 % points are reported only. Also
counts the SY ring programs that read the same constant.

    python tools/census_level_law.py --chain chain.jsonl --expect expect.jsonl --wav-dir wav

Provenance: EMPIRICAL (measurement script; the 6 dB bound is the task convention, ASSUMED).
"""

from __future__ import annotations

import argparse
import statistics
import sys
from collections import Counter
from pathlib import Path

import census_tap_gap as cg

#: Spread bound (dB) of a host-scale tap. ASSUMED: the bound of bean ns4-7d2q.
SPREAD_DB = 6.0
#: Minimum correlation of tap and native held level (dB values). ASSUMED convention of this tool.
MIN_CORR = 0.7
#: Layers of the program that the tap carries, per tap kind in the `program_expect.py` records.
LAYERS = {
    "pno2": ("synth_a", "synth_b", "synth_c"),
    "smp": ("piano_a",),  # the SMP ring tap is layer A only (D230)
    "pno1": ("organ_a", "organ_b"),
    "sy": ("synth_a", "synth_b", "synth_c"),
}
LAWS = {"none": None, "lin": 1, "sq": 2}


def layer_gain(expect: dict, kind: str, power: int | None) -> float:
    """`sum(gain * level^power)` of the sounding layers of the tap kind (`1.0` for `power` None)."""
    if power is None:
        return 1.0
    names = LAYERS[kind]
    return sum(
        v["gain"] * v["level"] ** power
        for n, v in expect.get("layers", {}).items()
        if n in names and v["gain"] > 0 and v["level"] > 0
    )


def spread(values: list[float], corr: float | None = None) -> dict:
    """Count, median, standard deviation, 5 / 95 % points of a list of gaps (dB) and the
    correlation of tap and native level (`corr`, given by the caller)."""
    if len(values) < 3:
        return {"n": len(values), "median": None, "sd": None, "p5": None, "p95": None, "corr": None}
    q = statistics.quantiles(values, n=20)
    return {"corr": corr,
        "n": len(values), "median": statistics.median(values), "sd": statistics.pstdev(values),
        "p5": q[0], "p95": q[-1],
    }  # fmt: skip


def law_table(rows: list[dict], expect: dict[str, dict]) -> dict[str, dict[str, dict]]:
    """`{tap kind: {law: spread}}` over the rows that have a gap and a positive layer gain."""
    out: dict[str, dict[str, dict]] = {}
    for kind in sorted({r["tap"] for r in rows if r["gap_db"] is not None and r["tap"]}):
        out[kind] = {}
        for law, power in LAWS.items():
            vals, taps, nats = [], [], []
            for r in rows:
                if r["tap"] != kind or r["gap_db"] is None:
                    continue
                g = layer_gain(expect.get(r["entry"], {}), kind, power)
                if g > 0:
                    vals.append(r["gap_db"] + cg.db(g))
                    taps.append(r["tap_db"] + cg.db(g))
                    nats.append(r["native_held_peak_db"])
            out[kind][law] = spread(vals, corr(taps, nats))
    return out


def corr(a: list[float], b: list[float]) -> float | None:
    """Pearson correlation (`None` below 3 points or for a constant series)."""
    if len(a) < 3 or statistics.pstdev(a) == 0 or statistics.pstdev(b) == 0:
        return None
    return statistics.correlation(a, b)


def is_host_scale(s: dict) -> bool:
    """Host scale: standard deviation under `SPREAD_DB` and a correlation of at least
    `MIN_CORR` with the native held level (a saturated tap has a small spread and no level)."""
    return (
        s["sd"] is not None
        and s["sd"] < SPREAD_DB
        and s["corr"] is not None
        and s["corr"] >= MIN_CORR
    )


def sy_saturated(chain: list[dict]) -> tuple[int, int]:
    """(programs on the most common SY ring peak, programs with a nonzero SY ring peak)."""
    peaks = [
        round(p, 6)
        for r in chain
        if (p := ((r.get("audio") or {}).get("sy") or {}).get("peak")) and p > 0
    ]
    return (Counter(peaks).most_common(1)[0][1], len(peaks)) if peaks else (0, 0)


def md(table: dict[str, dict[str, dict]], sat: tuple[int, int]) -> str:
    """Markdown table of the laws per tap kind."""
    f = lambda v: "n/a" if v is None else f"{v:+.1f}"  # noqa: E731
    L = [
        "| Tap | Law | n | Median gap dB | SD dB | 5 % | 95 % | Corr | Host scale |",
        "|---|---|---|---|---|---|---|---|---|",
    ]
    for kind, laws in table.items():
        for law, s in laws.items():
            L.append(
                f"| {kind} | {law} | {s['n']} | {f(s['median'])} | {f(s['sd'])} | {f(s['p5'])} | "
                f"{f(s['p95'])} | {f(s['corr'])} | {'yes' if is_host_scale(s) else 'no'} |"
            )
    L.append("")
    L.append(f"SY ring: {sat[0]} of {sat[1]} nonzero peaks on the same value.")
    return "\n".join(L)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    for name in ("chain", "expect", "wav-dir"):
        ap.add_argument(f"--{name}", type=Path, required=True)
    ns = ap.parse_args(argv)
    expect = {r["entry"]: r for r in cg.load_jsonl(ns.expect)}
    chain = cg.load_jsonl(ns.chain)
    rows = cg.build(chain, expect, ns.wav_dir)
    print(md(law_table(rows, expect), sy_saturated(chain)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
