#!/usr/bin/env python3
"""Aggregates the firmware-parity audit sweep (`docs/research/firmware-parity-audit.md`).

``fw_parity_sweep`` (crates/nord-tools) prints one JSON line per factory program: the base render
(engine defaults) and, per audited flag, the render with that ONE flag on, plus optional renders
at other host rates and velocities. This script

* ``summary``: counts, per flag, the programs that move by more than 3 dB RMS or 500 Hz centroid
  (the ranking criterion of the note), per engine family, and lists output-health findings;
* ``hw-spec``: writes an ``emu_vs_hw.py`` spec that renders each hardware clip with every flag of
  the matching scope on, so the gap score against the clip can be read per flag.

Numbers only; no audio, firmware or sample content is read or written.
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import math
import re
import statistics
import subprocess
import sys
from pathlib import Path
from typing import Any, Iterable

RMS_DB = 3.0  # ranking threshold: RMS change in dB
CENTROID_HZ = 500.0  # ranking threshold: centroid change in Hz
RATE_RMS_DB = 1.0  # a host-rate change beyond resampling: RMS change in dB
RATE_CENTROID_HZ = 250.0  # a host-rate change beyond resampling: centroid change in Hz
SILENT_DB = -120.0  # a base render under this is treated as silent
# Variants of one scope apply to these engine families (substring of the family name).
SCOPE_FAMILY = {"organ": "organ", "piano": "piano", "synth": "synth", "sample": "synth"}


def read_lines(path: Path) -> list[dict[str, Any]]:
    """The JSON lines of a sweep output."""
    return [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines() if x.strip()]


def family(program: dict[str, Any]) -> str:
    """Engine family of a program: the sections enabled in either scene, e.g. `piano+synth`."""
    c = program["census"]
    parts = [s for s in ("organ", "piano", "synth") if c["scene_1"].get(s) or c["scene_2"].get(s)]
    return "+".join(parts) or "none"


def rms_delta(var: dict[str, Any]) -> float | None:
    """RMS change of a render in dB, or None when it has no comparison.

    A render that went silent has no spectral deltas but keeps `d_rms_level_only_db`.
    """
    return var.get("d_rms_db", var.get("d_rms_level_only_db"))


def centroid_hz(var: dict[str, Any]) -> float | None:
    """Rounded centroid change in Hz, or None when the render has no spectral comparison."""
    return round(var["d_centroid_hz"], 0) if "d_centroid_hz" in var else None


def moved(var: dict[str, Any]) -> bool:
    """True when the variant render differs audibly from the base at all (0.05 dB or 5 Hz)."""
    return abs(rms_delta(var) or 0.0) > 0.05 or abs(var.get("d_centroid_hz", 0.0)) > 5.0


def over(var: dict[str, Any]) -> bool:
    """True when the variant exceeds the ranking criterion (3 dB RMS or 500 Hz centroid)."""
    return abs(rms_delta(var) or 0.0) > RMS_DB or abs(var.get("d_centroid_hz", 0.0)) > CENTROID_HZ


def audible(program: dict[str, Any]) -> bool:
    """False for a program whose base render panicked or is silent."""
    return "panic" not in program["base"] and program["base"]["rms_db"] > SILENT_DB


def percentile(xs: list[float], q: float) -> float:
    """Nearest-rank percentile of `xs` (0 for an empty list)."""
    if not xs:
        return 0.0
    s = sorted(xs)
    return s[max(0, min(len(s) - 1, math.ceil(q * len(s)) - 1))]


def variant_row(vid: str, programs: list[dict[str, Any]]) -> dict[str, Any]:
    """Impact of flag `vid` over the audible programs that carry it."""
    rows = [
        (p, p["variants"][vid]) for p in programs if audible(p) and vid in p.get("variants", {})
    ]
    ok = [(p, v) for p, v in rows if rms_delta(v) is not None]
    moved_ = [(p, v) for p, v in ok if moved(v)]
    over_ = [(p, v) for p, v in ok if over(v)]
    abs_rms = [abs(rms_delta(v) or 0.0) for _, v in moved_]
    by_family: dict[str, int] = {}
    for p, _ in over_:
        by_family[family(p)] = by_family.get(family(p), 0) + 1
    worst = sorted(
        over_ or moved_,
        key=lambda pv: (
            -max(abs(rms_delta(pv[1]) or 0.0), abs(pv[1].get("d_centroid_hz", 0.0)) / 170)
        ),
    )
    return {
        "id": vid,
        "programs": len(ok),
        "moved": len(moved_),
        "over": len(over_),
        "over_by_family": by_family,
        "median_abs_rms_db": round(statistics.median(abs_rms), 3) if abs_rms else 0.0,
        "p95_abs_rms_db": round(percentile(abs_rms, 0.95), 3),
        "max_abs_rms_db": round(max(abs_rms), 3) if abs_rms else 0.0,
        "max_abs_centroid_hz": round(
            max((abs(v.get("d_centroid_hz", 0.0)) for _, v in moved_), default=0.0), 1
        ),
        "max_abs_band_db": round(
            max((v.get("d_max_band_db", 0.0) for _, v in moved_), default=0.0), 2
        ),
        "new_over_0dbfs": sum(
            1 for p, v in rows if v.get("over_0dbfs", 0) > p["base"].get("over_0dbfs", 0)
        ),
        "new_non_finite": sum(1 for p, v in rows if v.get("non_finite", 0) > 0),
        "panics": sum(1 for _, v in rows if "panic" in v),
        "worst": [
            {
                "entry": p["entry"],
                "d_rms_db": round(rms_delta(v) or 0.0, 2),
                "d_centroid_hz": centroid_hz(v),
            }
            for p, v in worst[:3]
        ],
    }


def render_failures(renders: list[dict[str, Any]]) -> dict[str, int]:
    """Panics and health counters of renders of one group (rate, velocity, flag).

    A failed render has no deltas and would otherwise only lower a comparison count.
    """
    return {
        "panics": sum(1 for v in renders if "panic" in v),
        "non_finite_renders": sum(1 for v in renders if v.get("non_finite", 0) > 0),
        "at_full_scale_renders": sum(1 for v in renders if v.get("at_full_scale", 0) > 0),
    }


def rate_rows(programs: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Per host rate: programs whose default render changes beyond resampling."""
    out = []
    rates = sorted({r for p in programs for r in p.get("rates", {})}, key=float)
    for r in rates:
        rows = [
            (p, p["rates"][r])
            for p in programs
            if audible(p) and rms_delta(p.get("rates", {}).get(r, {})) is not None
        ]
        flagged = [
            (p, v)
            for p, v in rows
            if abs(rms_delta(v)) > RATE_RMS_DB
            or abs(v.get("d_centroid_hz", 0.0)) > RATE_CENTROID_HZ
        ]
        flagged.sort(key=lambda pv: -abs(rms_delta(pv[1])))
        out.append(
            {
                "rate_hz": float(r),
                **render_failures([p.get("rates", {}).get(r, {}) for p in programs if audible(p)]),
                "programs": len(rows),
                "flagged": len(flagged),
                "median_abs_rms_db": round(
                    statistics.median([abs(rms_delta(v)) for _, v in rows]), 3
                )
                if rows
                else 0.0,
                "median_abs_centroid_hz": round(
                    statistics.median(
                        [abs(v["d_centroid_hz"]) for _, v in rows if "d_centroid_hz" in v]
                    ),
                    1,
                )
                if any("d_centroid_hz" in v for _, v in rows)
                else None,
                "worst": [
                    {
                        "entry": p["entry"],
                        "d_rms_db": round(rms_delta(v), 2),
                        "d_centroid_hz": centroid_hz(v),
                    }
                    for p, v in flagged[:5]
                ],
            }
        )
    return out


def velocity_rows(programs: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Per family and velocity: median RMS change of the default render against velocity 100."""
    out = []
    for fam in sorted({family(p) for p in programs}):
        members = [p for p in programs if family(p) == fam and audible(p)]
        for v in sorted({v for p in members for v in p.get("velocities", {})}, key=int):
            # A silenced render has no spectral delta but keeps its level change.
            ds = [
                rms_delta(rec)
                for p in members
                if (rec := p.get("velocities", {}).get(v, {})) and rms_delta(rec) is not None
            ]
            renders = [p.get("velocities", {}).get(v, {}) for p in members]
            if ds or any("panic" in r for r in renders):
                out.append(
                    {
                        "family": fam,
                        "velocity": int(v),
                        **render_failures(renders),
                        "programs": len(ds),
                        "median_d_rms_db": round(statistics.median(ds), 2) if ds else None,
                        "min_d_rms_db": round(min(ds), 2) if ds else None,
                        "max_d_rms_db": round(max(ds), 2) if ds else None,
                    }
                )
    return out


def health(programs: list[dict[str, Any]]) -> dict[str, Any]:
    """Base-render output health: panics, NaN/Inf, clamp at full scale, silent programs."""
    base = [p for p in programs if "panic" not in p["base"]]
    clipped = sorted(base, key=lambda p: -p["base"].get("at_full_scale", 0))
    at_fs = [p for p in base if p["base"].get("at_full_scale", 0) > 0]
    measured = any("at_full_scale" in p["base"] for p in base)
    return {
        "programs": len(programs),
        "panics": [p["entry"] for p in programs if "panic" in p["base"]],
        "silent": [p["entry"] for p in base if p["base"]["rms_db"] <= SILENT_DB],
        "non_finite": [p["entry"] for p in base if p["base"]["non_finite"] > 0],
        "over_0dbfs_programs": sum(1 for p in base if p["base"]["over_0dbfs"] > 0),
        "at_full_scale_programs": len(at_fs) if measured else None,
        "at_full_scale_by_family": {
            f: sum(1 for p in at_fs if family(p) == f) for f in sorted({family(p) for p in at_fs})
        },
        "worst_at_full_scale": [
            {
                "entry": p["entry"],
                "samples": p["base"]["at_full_scale"],
                "peak_db": round(p["base"]["peak_db"], 2),
                "rms_db": round(p["base"]["rms_db"], 1),
            }
            for p in clipped[:8]
            if p["base"].get("at_full_scale", 0) > 0
        ],
        "base_peak_db_p95": round(percentile([p["base"]["peak_db"] for p in base], 0.95), 2),
    }


def summarize(programs: list[dict[str, Any]]) -> dict[str, Any]:
    """The machine-readable audit table."""
    ids: list[str] = []
    for p in programs:
        for vid in p.get("variants", {}):
            if vid not in ids:
                ids.append(vid)
    rows = sorted((variant_row(v, programs) for v in ids), key=lambda r: (-r["over"], -r["moved"]))
    return {
        "programs": len(programs),
        "criterion": {"rms_db": RMS_DB, "centroid_hz": CENTROID_HZ},
        "variants": rows,
        "rates": rate_rows(programs),
        "velocities": velocity_rows(programs),
        "health": health(programs),
    }


def hw_gaps(results: dict[str, Any]) -> dict[str, dict[str, Any]]:
    """Per flag and clip: gap score, change against the clip's default, RMS delta re the clip.

    `results` is the `emu_vs_hw.py --out` JSON (`segments[].variants[]` with `label`, `score`,
    `rms_delta_db`); the `default` variant of a clip is the reference.
    """
    out: dict[str, dict[str, Any]] = {}
    for seg in results["segments"]:
        rows = {v["label"]: v for v in seg["variants"]}
        base = rows["default"]
        out.setdefault("default", {})[seg["id"]] = {
            "score": round(base["score"], 2),
            "rms_delta_db": round(base["rms_delta_db"], 1),
        }
        for label, v in rows.items():
            if label == "default":
                continue
            out.setdefault(label, {})[seg["id"]] = {
                "score": round(v["score"], 2),
                "d_score": round(v["score"] - base["score"], 2),
                "rms_delta_db": round(v["rms_delta_db"], 1),
            }
    return out


def program_rows(programs: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """One row per (program, flag) where the flag moves the program (`moved`)."""
    rows = []
    for p in programs:
        if not audible(p):
            continue
        for vid, v in p.get("variants", {}).items():
            if "d_rms_db" in v and moved(v):
                rows.append(
                    {
                        "entry": p["entry"],
                        "family": family(p),
                        "variant": vid,
                        "d_rms_db": round(v["d_rms_db"], 2),
                        "d_centroid_hz": round(v["d_centroid_hz"], 0),
                        "d_max_band_db": round(v["d_max_band_db"], 2),
                    }
                )
    return rows


def hw_spec(
    segments: dict[str, Any], variants: Iterable[dict[str, Any]], ids: list[str]
) -> dict[str, Any]:
    """An `emu_vs_hw.py` spec: each clip of `ids` with the default and every flag of its scope."""
    out = []
    for seg in segments["segments"]:
        if seg["id"] not in ids:
            continue
        eng = seg["engine"].lower()
        fams = {f for f in ("organ", "piano", "synth") if f in eng} or {"synth"}
        chosen = [
            {"label": v["id"], "flags": list(v["args"])}
            for v in variants
            if v["scope"] in ("fx", "global") or SCOPE_FAMILY.get(v["scope"]) in fams
        ]
        out.append(
            {
                **{k: seg[k] for k in ("id", "entry", "engine", "at_s", "duration_s")},
                "variants": [{"label": "default"}, *chosen],
            }
        )
    return {"video": segments.get("video"), "segments": out}


AUDIO_DIRS = ("engine", "fx", "organ", "piano", "synth", "sinc", "dsp", "midi")
TAG_RE = re.compile(r"\b(VERIFIED|EMPIRICAL|ASSUMED)\b")


def count_tags(grep_lines: Iterable[str]) -> list[dict[str, Any]]:
    """Per-file counts of provenance tags from `git grep -n` lines (`path:line:text`).

    A line counts once per distinct tag it carries. `audio_path` is true for files under the
    audio directories of `crates/nord-core/src` (a path filter, not a call-graph proof).
    """
    files: dict[str, dict[str, int]] = {}
    for line in grep_lines:
        path, _, rest = line.partition(":")
        _, _, text = rest.partition(":")
        for tag in set(TAG_RE.findall(text)):
            files.setdefault(path, {"VERIFIED": 0, "EMPIRICAL": 0, "ASSUMED": 0})[tag] += 1
    out = []
    for path, c in sorted(files.items()):
        parts = path.split("/")
        top = parts[parts.index("src") + 1] if "src" in parts[:-1] else ""
        out.append(
            {
                "file": path,
                **c,
                "audio_path": top in AUDIO_DIRS or parts[-1].startswith(AUDIO_DIRS),
            }
        )
    return out


def git_grep_tags(root: str = "crates/nord-core/src") -> list[str]:
    """`git grep -n` lines carrying a provenance tag under `root`."""
    r = subprocess.run(
        ["git", "grep", "-n", "-E", "VERIFIED|EMPIRICAL|ASSUMED", "--", root],
        capture_output=True,
        text=True,
        check=False,
        encoding="utf-8",
    )
    return r.stdout.splitlines()


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("summary", help="aggregate a fw_parity_sweep JSON-lines file")
    s.add_argument("sweep")
    s.add_argument("--out")
    h = sub.add_parser("hw-spec", help="write an emu_vs_hw.py spec for the audited flags")
    h.add_argument("--segments", default="docs/research/data/emu_vs_hw_segments.json")
    h.add_argument("--variants", required=True, help="output of fw_parity_sweep --list-variants")
    h.add_argument("--ids", nargs="+", required=True)
    h.add_argument("--out", required=True)
    b = sub.add_parser("table", help="write the committed audit table and per-program CSV")
    b.add_argument("sweep")
    b.add_argument("--variants", required=True, help="fw_parity_sweep --list-variants output")
    b.add_argument("--hw", help="emu_vs_hw.py --out JSON of the hardware-clip runs")
    b.add_argument("--chord", help="base-only sweep of the standard chord (health)")
    b.add_argument("--stress", help="base-only sweep of an 11-note velocity-127 chord (health)")
    b.add_argument("--out", required=True)
    b.add_argument("--csv", required=True)
    t = sub.add_parser("provenance", help="per-file VERIFIED/EMPIRICAL/ASSUMED counts of nord-core")
    t.add_argument("--out", required=True)
    a = ap.parse_args(argv)
    if a.cmd == "provenance":
        rows = count_tags(git_grep_tags())
        lines = ["file,verified,empirical,assumed,audio_path"] + [
            f"{r['file']},{r['VERIFIED']},{r['EMPIRICAL']},{r['ASSUMED']},{int(r['audio_path'])}"
            for r in rows
        ]
        Path(a.out).write_text("\n".join(lines) + "\n", encoding="utf-8")
        return 0
    if a.cmd == "table":
        programs = read_lines(Path(a.sweep))
        table = summarize(programs)
        inv = {v["id"]: v for v in json.loads(Path(a.variants).read_text(encoding="utf-8"))}
        gaps = hw_gaps(json.loads(Path(a.hw).read_text(encoding="utf-8"))) if a.hw else {}
        for row in table["variants"]:
            row.update({k: inv[row["id"]][k] for k in ("scope", "args", "evidence")})
            row["hw_clips"] = gaps.get(row["id"], {})
        table["hw_default"] = gaps.get("default", {})
        table["health"] = {
            "primary_sweep": health(programs),
            **{
                name: health(read_lines(Path(path)))
                for name, path in (
                    ("chord_48_55_64_72_v100", a.chord),
                    ("stress_11_notes_v127", a.stress),
                )
                if path
            },
        }
        Path(a.out).write_text(json.dumps(table, indent=1) + "\n", encoding="utf-8")
        buf = io.StringIO()
        w = csv.writer(buf, lineterminator="\n")
        w.writerow(["entry", "family", "variant", "d_rms_db", "d_centroid_hz", "d_max_band_db"])
        for r in program_rows(programs):
            w.writerow(
                [
                    r["entry"],
                    r["family"],
                    r["variant"],
                    r["d_rms_db"],
                    f"{r['d_centroid_hz']:.0f}",
                    r["d_max_band_db"],
                ]
            )
        Path(a.csv).write_text(buf.getvalue(), encoding="utf-8")
        return 0
    if a.cmd == "summary":
        text = json.dumps(summarize(read_lines(Path(a.sweep))), indent=1)
        if a.out:
            Path(a.out).write_text(text + "\n", encoding="utf-8")
        else:
            print(text)
    else:
        seg = json.loads(Path(a.segments).read_text(encoding="utf-8"))
        var = json.loads(Path(a.variants).read_text(encoding="utf-8"))
        Path(a.out).write_text(
            json.dumps(hw_spec(seg, var, a.ids), indent=1) + "\n", encoding="utf-8"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
