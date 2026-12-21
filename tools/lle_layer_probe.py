#!/usr/bin/env python3
"""Probe which synth layer parameters reach the LLE DSP chips (D343).

Builds program variants (layer level, filter cutoff, filter envelope), runs `lle_engine_run` on
each with `--dump-msgs`, and reports (a) the host / FX1 levels against the firmware layer law
`(v / 127)^2` and (b) which message files differ between two variants.

Commands (the images directory `DIR` holds `arm/eeprom.bin`, see `docs/research/lle-engine-run.md`):

    lle_layer_probe.py variants PROGRAM.json OUTDIR     # edited JSON variants
    lle_layer_probe.py levels LOG...                    # per-stage peaks of run logs
    lle_layer_probe.py law LOG_A LOG_B LEVEL_A LEVEL_B  # layer gain ratio against (v/127)^2
    lle_layer_probe.py diff MSGS_A MSGS_B               # differing lines per message file

Numbers only; nothing from the firmware is written. Edited programs go through
`ns4 convert IN.json --to-ns4p OUT.ns4p` and `tools/arm_program_load.build_image` by the caller.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

# EMPIRICAL: variants of one Boxxx layer A, edited in the `ns4 inspect --json` form. `pan` is
# listed because the converter drops it (docs/research/lle-synth-layer-gain-path.md s3).
VARIANTS: dict[str, dict[str, Any]] = {
    "lv100": {"level": 1.0},
    "lv53": {"level": 0.52755904},
    "lv20": {"level": 0.2},
    "panL": {"pan": -1.0},
    "panR": {"pan": 1.0},
    "cut35": {},
    "cut2500": {"filter_cutoff_hz": 2500.0, "raw.cutoff_idx": 100},
    "env0": {"filter_env_amount": 0.0},
    "fltoff": {"filter_on": False},
}

_STAGE = re.compile(
    r"^\s+(\w+)\s+[\d.]+ ms\s+\w+\s+\d+\s+in ([\d.]+)/([\d.]+)/\S+/nf\d+\s+out ([\d.]+)/([\d.]+)/",
)
_HOST = re.compile(r"^host: \d+ frames, nonzero \d+, peak ([\d.]+), rms ([\d.]+)")


def layer_gain(level: float) -> float:
    """The firmware layer gain `(v / 127)^2` of a 0..1 level stored as the 7-bit value `v`.

    VERIFIED: `docs/research/synth-layer-level-law.md` s2 (handler `0xC011BB48`, 30 of 30 cases)."""
    v = round(level * 127.0)
    return (v / 127.0) ** 2


def edit_variant(program: dict[str, Any], edits: dict[str, Any]) -> dict[str, Any]:
    """A copy of `program` with the layer A edits applied (`raw.x` addresses the `raw` table)."""
    out = json.loads(json.dumps(program))
    layer = out["synth"]["layer_a"]
    for key, value in edits.items():
        if key.startswith("raw."):
            layer["raw"][key[4:]] = value
        else:
            layer[key] = value
    return out


def parse_levels(log: str) -> dict[str, dict[str, float]]:
    """Per-stage `in_peak`, `in_rms`, `out_peak`, `out_rms` and the `host` peak and rms."""
    res: dict[str, dict[str, float]] = {}
    for line in log.splitlines():
        m = _STAGE.match(line)
        if m:
            name, ip, ir, op, orms = m.groups()
            res[name] = {
                "in_peak": float(ip),
                "in_rms": float(ir),
                "out_peak": float(op),
                "out_rms": float(orms),
            }
            continue
        h = _HOST.match(line)
        if h:
            res["host"] = {"peak": float(h.group(1)), "rms": float(h.group(2))}
    return res


def gain_check(log_a: str, log_b: str, level_a: float, level_b: float) -> dict[str, float]:
    """Measured FX1 output ratio of two runs against the firmware ratio `g(a) / g(b)`.

    Also returns the unchanged tap peak of both runs, which must be equal when the gain is applied
    after the tone chip."""
    a, b = parse_levels(log_a), parse_levels(log_b)
    return {
        "measured": a["fx1"]["out_peak"] / b["fx1"]["out_peak"],
        "law": layer_gain(level_a) / layer_gain(level_b),
        "tap_a": a["pno2"]["out_peak"],
        "tap_b": b["pno2"]["out_peak"],
    }


def msg_lines(path: Path) -> list[str]:
    return path.read_text().splitlines() if path.exists() else []


TRUNCATED_MARKS = ("unrouted-TRUNCATED.txt", "msgs-TRUNCATED.txt")
TRUNCATED_MARK = TRUNCATED_MARKS[0]


def diff_dirs(a: Path, b: Path) -> dict[str, int]:
    """Lines that differ (by position, plus the length gap) per `*.msgs` file of two dumps."""
    for d in (a, b):
        if not d.is_dir():
            raise NotADirectoryError(f"{d}: not a dump directory")
        for mark in TRUNCATED_MARKS:
            if (d / mark).exists():
                raise ValueError(f"{d}: the dump is truncated ({mark}); not comparable")
    out: dict[str, int] = {}
    names = sorted({p.name for p in a.glob("*.msgs")} | {p.name for p in b.glob("*.msgs")})
    for n in names:
        x, y = msg_lines(a / n), msg_lines(b / n)
        out[n] = sum(p != q for p, q in zip(x, y, strict=False)) + abs(len(x) - len(y))
    return out


def main(argv: list[str]) -> int:  # pragma: no cover - thin CLI over the tested helpers
    if len(argv) < 2:
        print(__doc__)
        return 2
    cmd, args = argv[1], argv[2:]
    if cmd == "variants":
        base = json.loads(Path(args[0]).read_text())
        out = Path(args[1])
        out.mkdir(parents=True, exist_ok=True)
        for name, edits in VARIANTS.items():
            (out / f"{name}.json").write_text(json.dumps(edit_variant(base, edits)))
        print(f"wrote {len(VARIANTS)} variants to {out}")
    elif cmd == "levels":
        for p in args:
            print(p, json.dumps(parse_levels(Path(p).read_text())))
    elif cmd == "law":
        res = gain_check(
            Path(args[0]).read_text(),
            Path(args[1]).read_text(),
            float(args[2]),
            float(args[3]),
        )
        print(json.dumps(res))
    elif cmd == "diff":
        print(json.dumps(diff_dirs(Path(args[0]), Path(args[1])), indent=1))
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":  # pragma: no cover
    sys.exit(main(sys.argv))
