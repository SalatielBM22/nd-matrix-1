#!/usr/bin/env python3
"""Probe the DSP's LFO word at four LFO phases.

The LLE does not carry the LFO phase from PNO core 1 to core 2, so this writes the phase word
`DM(0xC00C8)` of core 2 with a `--dsp-message` while a note sounds and probes the stage output
`DM(0xC1E37)`. The program in `IMG/arm/eeprom.bin` must have a triangle LFO (`Dual Gates` here):
the waveform pointer `DM(0xC13A6)` is probed too, and any other wave is an error. Only numbers
are written.

    python tools/lle_lfo_output.py IMG --engine target/release/lle_engine_run \
        --out docs/research/data/synth-lfo-output.csv
"""

from __future__ import annotations

import argparse
import concurrent.futures
import subprocess
from pathlib import Path

PHASE_ADDR = 0x28800000 + 4 * 0xC00C8  # core 2 word, as a message addresses it
OUTPUT_WORD = 0xC1E37
WAVE_POINTER = 0xC13A6
TRIANGLE_STAGE = 0x12538C
PHASES = (0x00000000, 0x40000000, 0x80000000, 0xC0000000)
HEADER = "phase,word"


def command(engine: Path, image: Path, phase: int) -> list[str]:
    return [
        str(engine), "--dir", str(image), "--runs", "1", "--ticks", "5000",
        "--note-on", "2000:60:100", "--synth-tap", "--master-clock",
        "--dsp-message", f"3000:2:1:0x{PHASE_ADDR:08X}:0x{phase:08X}",
        "--probe", f"pno2:0x{OUTPUT_WORD:X}:1", "--probe", f"pno2:0x{WAVE_POINTER:X}:1",
    ]  # fmt: skip


def probed_word(output: str, addr: int) -> int:
    """The last value of the `lle_engine_run` probe line of `addr`."""
    prefix = f"probe pno2:0x{addr:x}+"
    line = next(ln for ln in output.splitlines() if ln.startswith(prefix))
    return int(line.split("last [")[1].split("]")[0].split()[0], 16)


def triangle_word(output: str) -> int:
    """The LFO word of a run, refused unless the triangle stage produced it."""
    wave = probed_word(output, WAVE_POINTER)
    if wave != TRIANGLE_STAGE:
        raise ValueError(f"the LFO wave is stage {wave:#x}, not the triangle")
    return probed_word(output, OUTPUT_WORD)


def row(phase: int, word: int) -> str:
    return f"{phase:08x},{word:08x}"


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)

    def probe(phase: int) -> int:
        cmd = command(ns.engine, ns.image, phase)
        return triangle_word(subprocess.run(cmd, capture_output=True, text=True, check=True).stdout)

    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        words = list(pool.map(probe, PHASES))
    lines = [HEADER, *(row(p, w) for p, w in zip(PHASES, words, strict=True))]
    ns.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
