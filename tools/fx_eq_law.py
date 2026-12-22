#!/usr/bin/env python3
"""Compares the port's Amp EQ words with a full ARM capture (`tools/fx_eq_capture.py`).

For every captured setting it prints the port's tone stack install (`fx_live_install eq`) and
compares the gain, pole and mid words. It reports the worst relative difference per knob sweep and
word, and the worst response difference of the mid band over the gain by frequency grid, for the
default words (tables) and for `firmware_fx.eq_word_laws` (`laws`).

    python tools/fx_eq_law.py eq-capture.csv --install target/release/fx_live_install

No firmware data is in this file. Results: `docs/research/fx-eq-words.md` s9.
"""

from __future__ import annotations

import argparse
import cmath
import csv
import math
import struct
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path

FRAME_RATE = 43402.34375
#: Word name, offset from the context base `i1`, and the ARM's DSP address (piano unit).
WORDS = (
    ("A", -0x20, 0xC19CC),
    ("B", -0x1F, 0xC19CD),
    ("E", -0x1C, 0xC19D0),
    ("F", -0x1B, 0xC19D1),
    ("D", -0x18, 0xC19D4),
    ("C", -0x17, 0xC19D5),
    ("a", -0x14, 0xC19D8),
)
RESPONSE_HZ = (20, 100, 200, 500, 1000, 2000, 4000, 6000, 8000, 12000, 16000)
#: Words below this magnitude are compared absolutely, scaled by it.
FLOOR = 0.01

Setting = tuple[str, int, int]


def f32(word: int) -> float:
    return struct.unpack("<f", struct.pack("<I", word))[0]


def read_capture(path: Path) -> dict[Setting, dict[int, float]]:
    """`(mode, gain, freq index) -> {address: value}`; the frequency is 64 where not swept."""
    out: dict[Setting, dict[int, float]] = {}
    with path.open(encoding="utf-8", newline="") as fh:
        for r in csv.DictReader(fh):
            key = (r["mode"], int(r["gain"] or 0), int(r["freq"] or 64))
            out.setdefault(key, {})[int(r["dm_word"], 16)] = f32(int(r["word"], 16))
    return out


def knobs(setting: Setting) -> tuple[int, int, int, int]:
    """`(bass, mid, treble, freq)` of a captured setting."""
    mode, gain, freq = setting
    bass, treble = (gain if mode == m else 0 for m in ("bass", "treble"))
    return bass, gain if mode in ("mid", "joint") else 0, treble, freq


def parse_install(text: str) -> dict[int, float]:
    """`{offset from i1: value}` of one `fx_live_install` printout."""
    head, *lines = text.split("\n")
    i1 = int(head.split()[3], 16)
    pairs = (line.split() for line in lines if line)
    return {int(a, 16) - i1: f32(int(w, 16)) for a, w in pairs}


def mid_response_db(b: float, c: float, d: float, hz: float, n: int = 4000) -> float:
    """Gain of the mid band alone (bass and treble neutral) at `hz`, from the impulse response."""
    step = cmath.exp(-2j * math.pi * hz / FRAME_RATE)
    z = w = prev = 0.0
    total, q = 0j, 1 + 0j
    for k in range(n):
        x = 1.0 if k == 0 else 0.0
        z += b * w
        w += b * ((x + prev) / 2 - z - c * w)
        prev = x
        total += (x + d * w) * q
        q *= step
    return 20 * math.log10(abs(total))


def compare(
    capture: dict[Setting, dict[int, float]], port: Callable[[Setting], dict[int, float]]
) -> tuple[dict[tuple[str, str], float], float]:
    """Worst word difference per `(mode, word)` and worst mid response difference (dB) over the
    joint settings."""
    worst: dict[tuple[str, str], float] = {}
    response = 0.0
    for setting, hw in capture.items():
        got = port(setting)
        for name, offset, address in WORDS:
            if address in hw:
                diff = abs(got[offset] - hw[address]) / max(abs(hw[address]), FLOOR)
                key = (setting[0], name)
                worst[key] = max(worst.get(key, 0.0), diff)
        if setting[0] == "joint":
            mid = [(hw[a], got[o]) for n, o, a in WORDS if n in "BCD"]
            (b, pb), (d, pd), (c, pc) = mid
            for hz in RESPONSE_HZ:
                diff = abs(mid_response_db(pb, pc, pd, hz) - mid_response_db(b, c, d, hz))
                response = max(response, diff)
    return worst, response


def installer(binary: Path, laws: bool) -> Callable[[Setting], dict[int, float]]:
    def port(setting: Setting) -> dict[int, float]:
        args = [str(binary), "eq", "2", *map(str, knobs(setting)), *(["laws"] if laws else [])]
        run = subprocess.run(args, capture_output=True, text=True, check=True)
        return parse_install(run.stdout)

    return port


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("capture", type=Path)
    ap.add_argument("--install", type=Path, default=Path("target/release/fx_live_install"))
    ns = ap.parse_args(argv)
    capture = read_capture(ns.capture)
    for label, laws in (("tables", False), ("laws", True)):
        worst, response = compare(capture, installer(ns.install, laws))
        for (mode, name), diff in sorted(worst.items()):
            print(f"{label:6} {mode:6} {name} {diff:.3%}")
        print(f"{label:6} joint mid response: worst {response:.2f} dB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
