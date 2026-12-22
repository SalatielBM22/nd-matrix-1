#!/usr/bin/env python3
"""How often the full-sound oracle (`lle_engine_run`) calls an FX effect, in output frames.

    uv run python tools/lle_fx_call_rate.py --work W --lle-dir .reference/lle166 \
        --oracle-exe target/release/lle_engine_run

`W` is a `lle_full_census.py` work directory and `--slug` a program with Spin on piano A. The
program is rendered twice, a few ticks apart, and the Spin rotor phase is read from FX core 1
after each run. The phase moves by the speed word once per call, so the two readings give the
number of calls, and the frame counts give the frames between calls. The block word says how many
frames one call handles. The firmware calls each FX unit once per 2 frames and a piano unit
handles 2 (`docs/research/fx-unit-rates.md`), so anything above 2 means skipped frames.
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

import lle_full_census as fc

#: `I1` of the piano Spin instance row (`fx_mod2_laws.UNITS`).
SPIN_ROW = 0xC1174
#: Context offsets: rotor speed, rotor phase, block count (`fw_mod2_run`, routine `0x123557`).
SPEED, PHASE, BLOCKS = -12, -10, 0x21
TICKS = (14_000, 14_040)


def probes() -> list[str]:
    """The `--probe` arguments: speed to phase (3 words), then the block count."""
    windows = [(SPIN_ROW + SPEED, PHASE - SPEED + 1), (SPIN_ROW + BLOCKS, 1)]
    return [a for addr, n in windows for a in ("--probe", f"fx1:{addr:#x}:{n}")]


def parse(report: str) -> dict[str, int]:
    """Speed, phase, block count and host frames of one `lle_engine_run` report."""
    words = {
        int(addr, 16): [int(w, 16) for w in last.split()]
        for addr, last in re.findall(r"probe fx1:(0x\w+)\+.*?last \[([0-9a-f ]+)\]", report)
    }
    frames = re.search(r"host: (\d+) frames", report)
    speed, blocks = words.get(SPIN_ROW + SPEED), words.get(SPIN_ROW + BLOCKS)
    if not speed or not blocks or not frames:
        raise ValueError("the report lacks the probe or host lines")
    return {
        "speed": speed[0],
        "phase": speed[PHASE - SPEED],
        "blocks": blocks[0],
        "frames": int(frames[1]),
    }


def call_rate(first: dict[str, int], second: dict[str, int]) -> dict[str, float]:
    """Frames between calls and the share of frames the unit handles, from two runs."""
    if first["speed"] != second["speed"] or not first["speed"]:
        raise ValueError("the rotor speed is zero or still ramping")
    calls = ((second["phase"] - first["phase"]) % 2**32) / first["speed"]
    if calls <= 0:
        raise ValueError("the rotor phase did not move")
    frames_per_call = (second["frames"] - first["frames"]) / calls
    handled = 2 * second["blocks"]
    return {
        "calls": calls,
        "frames_per_call": frames_per_call,
        "handled_per_call": handled,
        "share": handled / frames_per_call,
    }


def run(ns: argparse.Namespace, row: dict, ticks: int, scratch: Path) -> dict[str, int]:
    """One oracle render of `row` for `ticks` ticks, parsed."""
    world = scratch / "world"
    fc.build_world(world, ns.lle_dir, row, "wet")
    cmd = [str(ns.oracle_exe), "--dir", str(world), "--wav", str(scratch / "out.wav")]
    cmd += [*fc.oracle_config(row, "wet", None), "--ticks", str(ticks), *probes()]
    r = subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        timeout=fc.TIMEOUT_S,
        check=False,
        env=os.environ | fc.ORACLE_ENV,
    )
    shutil.rmtree(world, ignore_errors=True)
    if r.returncode != 0:
        raise RuntimeError(r.stderr[-600:])
    return parse(r.stdout)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--lle-dir", type=Path, required=True)
    ap.add_argument("--oracle-exe", type=Path, required=True)
    ap.add_argument("--slug", default="Bank_A__Spin_EP_Whl")
    ns = ap.parse_args(argv)
    row = next(r for r in fc.load_index(ns.work) if r["slug"] == ns.slug)
    with tempfile.TemporaryDirectory() as tmp:
        first, second = (run(ns, row, t, Path(tmp)) for t in TICKS)
    out = call_rate(first, second)
    print(
        f"{out['calls']:.0f} calls: one per {out['frames_per_call']:.2f} frames, "
        f"{out['handled_per_call']} frames a call, {100 * out['share']:.0f}% of the signal"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
