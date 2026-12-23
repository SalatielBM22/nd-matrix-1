#!/usr/bin/env python3
"""Synth-unit amp cabinet (routine `0x122B1D`, core 1 copy `0x123491`): check and verify.

The synth FX units run their cabinet at twice the DSP frame rate with their own words. Per channel

    y[n] = sum_k fir[k] x[n - k] + gain * cascade(x[n - delay])

where `cascade` is twelve biquads in series. `fx/fw_synth_cab*.rs` reads the words from the user's
OS update file at run time (D128); this tool proves the offsets and the equation.

    python tools/fx_synth_cabinet.py check target/amp_u0.csv target/fw_unpacked/bank0_CODE.bin
    python tools/fx_synth_cabinet.py verify target/FX/core1_sram.bin \\
        target/bulk/fx_core1.script target/amp_u0.csv
    python tools/fx_synth_cabinet.py compare target/amp_u0.csv

`amp_u0.csv` is `fx_clients.py --slots ... --slot Amp --units 0 --types-only` (synth unit L0),
`fx_core1.script` comes from `arm_bulk_tables.py capture`. `verify` calls the routine in `sharc-fx`
with its real context, the FX core 1 pass block in front (it advances the rings and re-bases them
every 8 passes) and the SHARC+ FIR0 accelerator, which computes the older 66 of the 130 taps.
`compare` prints how much louder or quieter this cabinet is than the organ and piano one
(`fx/fw_cabinet_taps.rs`) at the same frequencies. Evidence: `docs/research/fx-synth-cabinet.md`.
"""

from __future__ import annotations

import argparse
import cmath
import csv
import math
import random
import re
import struct
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

SECTIONS = 12
#: DSP frame rate in Hz (`docs/research/dsp-frame-rate.md`); synth units run at twice it.
FRAME_RATE = 43402.34375
ORGAN_TAPS = Path(__file__).resolve().parents[1] / "crates/nord-core/src/fx/fw_cabinet_taps.rs"
COMPARE_HZ = (60, 100, 250, 500, 1000, 2000, 3000, 4000, 6000, 8000, 10000, 12000, 15000)
#: DM words of the type switch for synth unit L0 (bank: stride 6 per section, 5 used).
BANK, GAIN_CELL, DELAY_CELL, TAPS, N_TAPS = 0xB0800, 0xB084A, 0xB0866, 0x94030, 130
#: Offsets in `bank0_CODE` of OS v1.66: section bank, FIR head, FIR words, output gain.
ARM = {
    1: (0x442434, 0x442554, 114, 0x2055DC),
    3: (0x441C0C, 0x441D2C, 114, 0x2055E0),
    5: (0x44271C, 0x44283C, 123, 0x2055C0),
}
#: FX core 1: cabinet routine, its context, the pass block and the FIR0 registers.
ROUTINE, CONTEXT, PASS = 0x123491, 0xB0868, (0x12134B, 0x1213F3)
RETURN, IN_ADDR = 0x120000, 0xB4000
CHNPTR, CTL1 = 0x310C3070, 0x310C3000
#: `FIR0_CHNPTR` the boot writes, and the last core 1 TCB's link word. In hardware the chain goes on
#: through the core 2 TCBs and back; here it loops over the 6 core 1 TCBs.
CHAIN_HEAD, CHAIN_LINK = 0x0A0B08F4, 0xB0D15
#: `EN`, 6 channels, `DMAEN`: what core 2 writes (`0x117`, 12 channels) cut to core 1's six.
KICK = 0x10B


def bits(x: float) -> int:
    return struct.unpack("<I", struct.pack("<f", x))[0]


def flt(word: int) -> float:
    return struct.unpack("<f", struct.pack("<I", word))[0]


@dataclass
class Cabinet:
    fir: list[float]  # lag 0 first
    delay: int
    gain: float
    sections: list[list[float]]  # b0 b1 a1 b2 a2


def type_words(capture: Path, kind: int) -> dict[int, int]:
    """Words the switch to amp type `kind` sends to synth unit L0."""
    with capture.open(encoding="utf-8") as fh:
        return {
            int(r["dm_word"], 16): int(r["word"], 16)
            for r in csv.DictReader(fh)
            if r["stage"] == "type" and r["type"] == str(kind)
        }


def cabinet_words(words: dict[int, int]) -> dict[int, int]:
    """The part of `words` the cabinet reads: bank, gain, count, delay and taps."""
    return {a: w for a, w in words.items() if BANK <= a <= DELAY_CELL or TAPS <= a < TAPS + N_TAPS}


def cabinet_of(words: dict[int, int]) -> Cabinet:
    """The equation's parameters from the DM words (the FIR is stored oldest first)."""
    delay_words = words[DELAY_CELL] - (1 << 32)
    return Cabinet(
        fir=[flt(words[TAPS + N_TAPS - 1 - k]) for k in range(N_TAPS)],
        delay=-delay_words // 2,
        gain=flt(words[GAIN_CELL]),
        sections=[[flt(words.get(BANK + 6 * s + i, 0)) for i in range(5)] for s in range(SECTIONS)],
    )


def model(cab: Cabinet, x: list[float]) -> list[float]:
    """`y` of one channel for the input `x`."""
    v = [x[n - cab.delay] if n >= cab.delay else 0.0 for n in range(len(x))]
    for b0, b1, a1, b2, a2 in cab.sections:
        s1 = s2 = 0.0
        for n, inp in enumerate(v):
            y = b0 * inp + s1
            s1 = b1 * inp - a1 * y + s2
            s2 = b2 * inp - a2 * y
            v[n] = y
    fir = [(k, c) for k, c in enumerate(cab.fir) if c != 0.0]
    return [
        sum(c * x[n - k] for k, c in fir if k <= n) + cab.gain * v[n] for n in range(len(x))
    ]  # fmt: skip


def check(capture: Path, code: bytes) -> list[str]:
    """Differences between the ARM image words and the type-switch capture (empty: all equal)."""

    def word(off: int) -> int:
        return struct.unpack_from("<I", code, off)[0]

    bad = []
    for kind in range(1, 7):
        bank, head, n, gain = ARM[kind - (kind + 1) % 2]
        got = type_words(capture, kind)
        sent = [got.get(BANK + 6 * s + i) for s in range(SECTIONS) for i in range(5)]
        if sent != [word(bank + 4 * i) for i in range(5 * SECTIONS)]:
            bad.append(f"type {kind}: section bank differs")
        fir = [got.get(TAPS + N_TAPS - 1 - k) for k in range(N_TAPS)]
        if fir != [word(head + 4 * k) if k < n else 0 for k in range(N_TAPS)]:
            bad.append(f"type {kind}: FIR differs")
        if got.get(GAIN_CELL) != word(gain):
            bad.append(f"type {kind}: gain differs")
        delay = cabinet_of(got).delay
        if delay != (121 if kind >= 5 else 114):
            bad.append(f"type {kind}: delay {delay}")
    return bad


def script_words(path: Path) -> dict[int, int]:
    """`{address: word}` of a boot script (`width address word` per line)."""
    rows = (line.split() for line in path.read_text(encoding="utf-8").splitlines())
    return {int(p[1], 16): int(p[2], 16) for p in rows if len(p) == 3}


def oracle_args(memory: dict[int, int], left: list[float], right: list[float]) -> list[str]:
    """`sharc-fx` arguments for `len(left) // 4` calls (4 stereo frames each)."""
    args = ["--boot", "100000", "--fir-accel", "--pre", f"{PASS[0]:#x}:{PASS[1]:#x}"]
    args += ["--call", f"{ROUTINE:#x}", "--until", f"{RETURN:#x}", "--calls", str(len(left) // 4)]
    for a in sorted(cabinet_words(memory)):
        args += ["--poke", f"0:{a:#x}={memory[a]:#x}"]
    args += ["--poke", f"0:{CHNPTR:#x}={CHAIN_HEAD:#x}"]
    args += ["--poke", f"0:{CHAIN_LINK:#x}={CHAIN_HEAD:#x}"]
    for k in range(len(left) // 4):
        if k % 8 == 1:  # the pass after the re-base: the other core restarts the accelerator
            args += ["--poke", f"{k}:{CTL1:#x}={KICK:#x}"]
        for f in range(4):
            args += ["--poke", f"{k}:{IN_ADDR + 2 * f:#x}={bits(left[4 * k + f]):#x}"]
            args += ["--poke", f"{k}:{IN_ADDR + 2 * f + 1:#x}={bits(right[4 * k + f]):#x}"]
    for reg, v in (("I0", IN_ADDR), ("I1", CONTEXT), ("M0", 0), ("M2", 2), ("M9", 1)):
        args += ["--set", f"{reg}={v:#x}"]
    return args + ["--dump", f"{IN_ADDR:#x}:8"]


def parse_output(text: str) -> tuple[list[float], list[float]]:
    words = [int(p[2], 16) for p in (ln.split() for ln in text.splitlines()) if p[0] == "dump"]
    return [flt(w) for w in words[0::2]], [flt(w) for w in words[1::2]]


def run_oracle(
    binary: Path, image: Path, memory: dict[int, int], left: list[float], right: list[float]
) -> tuple[list[float], list[float]]:
    with tempfile.NamedTemporaryFile("w", suffix=".args", delete=False) as fh:
        fh.write("\n".join(oracle_args(memory, left, right)))
    try:
        done = subprocess.run(
            [str(binary), str(image), f"@{fh.name}"], capture_output=True, text=True, check=False
        )
    finally:
        Path(fh.name).unlink(missing_ok=True)
    if done.returncode != 0:
        raise RuntimeError(f"sharc-fx failed: {done.stderr.strip()}")
    return parse_output(done.stdout)


def error_db(got: list[float], want: list[float]) -> float:
    """Largest difference over the largest reference sample, in dB."""
    peak = max(map(abs, want))
    worst = max(abs(a - b) for a, b in zip(got, want, strict=True))
    return 20 * math.log10(worst / peak + 1e-12)


def signals(frames: int) -> dict[str, list[float]]:
    rng = random.Random(1)
    impulse = [0.0] * frames
    impulse[40] = 1.0
    noise = [flt(bits(rng.uniform(-0.5, 0.5))) for _ in range(frames)]
    return {"impulse": impulse, "noise": noise}


def verify(binary: Path, image: Path, script: Path, capture: Path, frames: int) -> list[str]:
    """One line per amp type and signal: oracle against the equation, and the oracle against
    itself with the input scaled by 3 (its own rounding floor)."""
    boot = script_words(script)
    out = []
    for kind in range(1, 7):
        sent = type_words(capture, kind)
        cab = cabinet_of(sent)
        for name, x in signals(frames).items():
            silent = [0.0] * frames
            left, right = run_oracle(binary, image, boot | sent, x, silent)
            tripled, _ = run_oracle(binary, image, boot | sent, [3.0 * v for v in x], silent)
            floor = error_db([v / 3.0 for v in tripled], left)
            out.append(
                f"type {kind} {name:7}: model {error_db(left, model(cab, x)):7.1f} dB, "
                f"oracle scaled by 3 {floor:7.1f} dB, other channel {max(map(abs, right)):g}"
            )
    return out


def organ_taps(source: str) -> dict[int, list[float]]:
    """`{type: impulse response at F}` from the committed words of `fw_cabinet_taps.rs`."""
    out = {}
    for kind, body in re.findall(r"TAPS_(\d): \[u32; \d+\] = \[(.*?)\];", source, re.S):
        out[int(kind)] = [flt(int(w, 16)) for w in re.findall(r"0x[0-9a-f]+", body)]
    return out


def magnitude(h: list[float], hz: float, rate: float) -> float:
    step = cmath.exp(-2j * math.pi * hz / rate)
    acc, phase = 0j, 1 + 0j
    for v in h:
        acc += v * phase
        phase *= step
    return abs(acc)


def compare(capture: Path, organ: dict[int, list[float]]) -> list[str]:
    """Synth over organ cabinet gain in dB at `COMPARE_HZ`, one line per cabinet."""
    out = ["Hz    " + " ".join(f"{hz:>6}" for hz in COMPARE_HZ)]
    for kind, name in ((1, "Twin"), (3, "JC"), (5, "Small")):
        impulse = [1.0] + [0.0] * 4095
        synth = model(cabinet_of(type_words(capture, kind)), impulse)
        db = [
            20
            * math.log10(
                magnitude(synth, hz, 2 * FRAME_RATE) / magnitude(organ[kind], hz, FRAME_RATE)
            )
            for hz in COMPARE_HZ
        ]
        out.append(f"{name:6}" + " ".join(f"{v:+6.1f}" for v in db))
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check")
    c.add_argument("capture", type=Path)
    c.add_argument("code", type=Path)
    v = sub.add_parser("verify")
    v.add_argument("image", type=Path)
    v.add_argument("script", type=Path)
    v.add_argument("capture", type=Path)
    v.add_argument("--sharc-fx", type=Path, default=Path("target/release/sharc-fx"))
    v.add_argument("--frames", type=int, default=1600)
    d = sub.add_parser("compare")
    d.add_argument("capture", type=Path)
    a = ap.parse_args(argv)
    if a.cmd == "compare":
        organ = organ_taps(ORGAN_TAPS.read_text(encoding="utf-8"))
        print("\n".join(compare(a.capture, organ)))
        return 0
    if a.cmd == "check":
        bad = check(a.capture, a.code.read_bytes())
        print("\n".join(bad) if bad else "all six types: bank, FIR, gain and delay equal")
        return 1 if bad else 0
    print("\n".join(verify(a.sharc_fx, a.image, a.script, a.capture, a.frames)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
