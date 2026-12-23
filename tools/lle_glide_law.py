#!/usr/bin/env python3
"""Measure the firmware glide: the DSP rate table and how far a voice's pitch moves.

`table` fits the geometric series of the rate table in the PNO core 2 SRAM image. `run` plays two
notes on the whole machine (`lle_engine_run`) with a mono program, writes the Glide word of strip 0
and probes the voice pitch (`DM 0xC2716`, one semitone = `2**24`) at several ticks; each row is the
movement between two probes. Only numbers are written.

    python tools/lle_glide_law.py table IMG/PNO/core2_sram.bin
    python tools/lle_glide_law.py run IMG --engine target/release/lle_engine_run \
        --out docs/research/data/synth-glide-law.csv

`IMG` is the image directory of `nord_lle::load` with a mono program in `arm/eeprom.bin`
(`Cut Trough Lead` here). About 30 s per probe, run four at a time.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import math
import struct
import subprocess
from pathlib import Path

TABLE_WORD = 0xB1259  # word of the entry for knob 64; `i = knob - 64` indexes it
PITCH_WORD = 0xC2716
GLIDE_WORD_ADDR = 0x28800000 + 4 * 0xE0037  # strip 0 word 55, as the ARM addresses it
TICK_HZ = 24_000
PASSES_PER_SEC = 43_402.34375 / 2
NOTE_A, NOTE_B = 2000, 5000  # ticks of the two note-ons
# (knob, first note, second note, probe ticks); the first tick is after the second note-on
CASES = (
    (33, 48, 72, (5100, 5300, 5600)),
    (54, 84, 48, (5100, 5300, 5500)),
    (64, 60, 72, (5100, 5600, 6200)),
    (84, 72, 60, (5200, 6200, 8000)),
    (104, 48, 84, (6000, 8000, 10000)),
)
HEADER = "raw,distance,passes,moved"


def glide_word(raw: int) -> int:
    """The strip word of knob `raw`: top byte `raw - 64`."""
    return ((raw - 64) & 0xFF) << 24


def semitones(word: int) -> float:
    """Signed pitch word to semitones."""
    return (word - (1 << 32) if word >> 31 else word) / (1 << 24)


def fit_table(values: dict[int, float]) -> tuple[float, float, float]:
    """`(T(0), T(i) / T(i + 1), largest relative error)` of a least-squares geometric fit."""
    n = len(values)
    mx = sum(values) / n
    my = sum(math.log(v) for v in values.values()) / n
    num = sum((x - mx) * (math.log(v) - my) for x, v in values.items())
    slope = num / sum((x - mx) ** 2 for x in values)
    a = math.exp(my - slope * mx)
    worst = max(abs(a * math.exp(slope * x) / v - 1) for x, v in values.items())
    return a, math.exp(-slope), worst


def read_table(sram: bytes) -> dict[int, float]:
    """Entries `i = -63..=63` (Q31) of the rate table."""
    return {
        i: struct.unpack_from("<i", sram, 4 * (TABLE_WORD + i))[0] / 2**31 for i in range(-63, 64)
    }


def passes(ticks: int) -> int:
    """DSP passes in a stretch of ARM ticks."""
    return round(ticks * PASSES_PER_SEC / TICK_HZ)


def command(engine: Path, image: Path, ticks: int, raw: int, a: int, b: int) -> list[str]:
    return [
        str(engine), "--dir", str(image), "--runs", "1", "--ticks", str(ticks),
        "--note-on", f"{NOTE_A}:{a}:100", "--note-on", f"{NOTE_B}:{b}:100",
        "--synth-tap", "--master-clock", "--probe", f"pno2:0x{PITCH_WORD:X}:1",
        "--dsp-message", f"1900:2:1:0x{GLIDE_WORD_ADDR:08X}:0x{glide_word(raw):08X}",
    ]  # fmt: skip


def probed_word(output: str) -> int:
    """The last value of the probe line of `lle_engine_run`."""
    line = next(ln for ln in output.splitlines() if ln.startswith("probe "))
    return int(line.split("last [")[1].split("]")[0].split()[0], 16)


def rows(raw: int, a: int, b: int, ticks: tuple[int, ...], pitches: list[float]) -> list[str]:
    return [
        f"{raw},{abs(b - a)},{passes(t1 - t0)},{abs(p1 - p0):.4f}"
        for t0, t1, p0, p1 in zip(ticks, ticks[1:], pitches, pitches[1:], strict=False)
    ]


def measure(engine: Path, image: Path) -> list[str]:  # pragma: no cover - needs the firmware
    def probe(case: tuple, ticks: int) -> float:
        raw, a, b, _ = case
        out = subprocess.run(
            command(engine, image, ticks, raw, a, b), capture_output=True, text=True, check=True
        )
        return semitones(probed_word(out.stdout))

    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        jobs = [[pool.submit(probe, c, t) for t in c[3]] for c in CASES]
        out: list[str] = []
        for case, job in zip(CASES, jobs, strict=True):
            out.extend(rows(*case, [j.result() for j in job]))
    return out


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("table").add_argument("sram", type=Path)
    run = sub.add_parser("run")
    run.add_argument("image", type=Path)
    run.add_argument("--engine", type=Path, required=True)
    run.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)
    if ns.cmd == "table":
        a, ratio, worst = fit_table(read_table(ns.sram.read_bytes()))
        print(f"T(0) {a:.9f} ratio {ratio:.8f} max relative error {worst:.1e}")
    else:
        lines = [HEADER, *measure(ns.engine, ns.image)]
        ns.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
