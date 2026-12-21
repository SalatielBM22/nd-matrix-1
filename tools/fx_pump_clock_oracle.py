#!/usr/bin/env python3
"""PUMP duck rate at several tempos: SHARC oracle against the native `--pump-clock-law` stage.

The firmware PUMP (`kFx1Type` 10, routine `0x122D2C`) reads its LFO position from the Master Clock
word (`c[-29]` -> `DM(0xC0C70)`, copied from `DM(0xC0230)`), multiplied by `N = c[-28]`. The word is
the PNO core 1 accumulator `DM(0xB0164)`: `word += R1 >> 8` per PNO pass (`F / 2`), with
`R1 = round(bpm * 2^40 / (960 F))` (`docs/research/pump-clock-writer.md`, D316; the transfer to the
FX chip is a straight copy, D353). The FX pass runs once per 4 frames, so the word the routine
sees advances by `2 * (R1 >> 8)` per oracle pass.

This script installs the PUMP routine in the oracle (`fx_live_install 1 10`), points `c[-29]` at a
spare context word, writes that word before every pass with the law above, feeds a steady sine
and measures the duck rate (spectral peak of the output envelope). The native side is
`fx_live_native mod1 --ty 10 --bpm B --beats 32/N --pump-clock-law`. Expected rate:
`bpm / 60 * N / 32` Hz (2.10 Hz at 126 BPM, N = 32; free run 6.11 Hz at rate 73 is the other
mode and not measured here).

    python tools/fx_pump_clock_oracle.py --image FX/core1_sram.bin [--out DIR]

Needs `sharc-fxlive`, `fx_live_native`, `fx_live_install` (`cargo build --release -p nord-sharc
-p nord-tools`) and the local FX image. Only derived numbers are printed; nothing firmware-derived
is written.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fx_oracle_live as live  # noqa: E402

FRAME_RATE = live.FRAME_RATE
CLOCK_ADDRESS = live.CHOR_I1 + 0x2A  # spare context word `c[0x2A]` (fw_pump_clock.rs)
POINTER, MULTIPLIER = live.CHOR_I1 - 29, live.CHOR_I1 - 28
LEAD_PASSES = 3000  # the master stage fades in over about 2000 passes


def arm_word(bpm: float) -> int:
    """`R1` the ARM sends to PNO core 1 `DM(0xB016E)` (VERIFIED, `fw_pump_clock::arm_increment`)."""
    return round(bpm * 2**40 / (960 * FRAME_RATE))


def clock_script(words: list[tuple[int, int]], bpm: float, passes: int) -> str:
    """Install words, the pointer and `N` overrides, then the clock word before every pass."""
    step = 2 * (arm_word(bpm) >> 8)
    lines = [f"0 0x{a:X} 0x{w:08X}" for a, w in words]
    lines.append(f"0 0x{POINTER:X} 0x{CLOCK_ADDRESS:X}")
    lines += [f"{p} 0x{CLOCK_ADDRESS:X} 0x{(p * step) & 0xFFFFFFFF:08X}" for p in range(passes)]
    return "\n".join(lines) + "\n"


def duck_rate(y: np.ndarray, rate: float) -> float:
    """Frequency (Hz) of the strongest component of the 1 Hz to 12 Hz output envelope."""
    env = np.abs(y[:, 0].astype(np.float64))
    k = int(0.004 * rate)  # 4 ms moving average
    env = np.convolve(env, np.ones(k) / k, mode="same")[:: k // 2]
    r = rate / (k // 2)
    env -= env.mean()
    n = 1 << (len(env) * 8).bit_length()  # zero padded for a fine peak
    s = np.abs(np.fft.rfft(env * np.hanning(len(env)), n))
    f = np.fft.rfftfreq(n, 1 / r)
    m = (f >= 0.5) & (f <= 12)
    i = np.flatnonzero(m)[np.argmax(s[m])]
    a, b, c = s[i - 1], s[i], s[i + 1]
    d = 0.5 * (a - c) / (a - 2 * b + c) if (a - 2 * b + c) else 0.0
    return float(f[i] + d * (f[1] - f[0]))


def run(cmd: list[str]) -> str:
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout


def one(args: argparse.Namespace, bpm: float, n: int) -> tuple[float, float]:
    """(oracle rate, native rate) in Hz at `bpm` and multiplier `n` (division `32 / n` beats)."""
    frames = int(args.seconds * FRAME_RATE) // 4 * 4
    lead = LEAD_PASSES * 4
    sig = (0.25 * np.sin(2 * np.pi * 440 * np.arange(lead + frames) / FRAME_RATE)).astype(
        np.float32
    )
    sig = np.stack([sig, sig], axis=1)
    sig[:lead] = 0.0
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(args.keep) if args.keep else Path(tmp)
        out.mkdir(parents=True, exist_ok=True)
        live.write_wav(out / "in.wav", sig)
        inst = run([args.install, "1", "10", "73", "64"]).splitlines()
        pc = int(inst[0].split()[1], 16)
        words = [(int(a, 16), int(w, 16)) for a, w in (ln.split() for ln in inst[1:])]
        words += live.install(pc, live.CHOR_I1)
        words.append((MULTIPLIER, n))
        passes = (lead + frames) // 4
        (out / "w.script").write_text(clock_script(words, bpm, passes))
        run([args.sharc, args.image, "--core", "1", "--passes", str(passes),
             "--in-wav", str(out / "in.wav"), "--script", str(out / "w.script"),
             "--wav", str(out / "oracle.wav")])  # fmt: skip
        nat = [args.native, "mod1", str(out / "in.wav"), str(out / "native.wav"), "--ty", "10",
               "--rate", "73", "--pass-frames", "4", "--bpm", str(bpm),
               "--beats", str(32 / n), "--pump-clock-law"]  # fmt: skip
        run(nat)
        ora = live.read_wav(out / "oracle.wav")[lead:]
        nav = live.read_wav(out / "native.wav")[lead:]
    return duck_rate(ora, FRAME_RATE), duck_rate(nav, FRAME_RATE)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument(
        "--image", required=True, help="FX core1_sram.bin (tools/ns4_dsp_ldr.py --sram)"
    )
    ap.add_argument("--sharc", default=str(live.REPO / "target/release/sharc-fxlive"))
    ap.add_argument("--native", default=str(live.REPO / "target/release/fx_live_native"))
    ap.add_argument("--install", default=str(live.REPO / "target/release/fx_live_install"))
    ap.add_argument("--keep", help="keep the WAVs and the script of the (last) case in DIR")
    ap.add_argument("--seconds", type=float, default=8.0)
    ap.add_argument("--bpm", type=float, nargs="*", default=[60, 90, 126, 150, 200])
    ap.add_argument("--n", type=int, nargs="*", default=[32])
    args = ap.parse_args(argv)
    print("bpm      N  expected_hz  oracle_hz  native_hz  oracle_err_pct  native_err_pct")
    worst = 0.0
    for n in args.n:
        for bpm in args.bpm:
            exp = bpm / 60 * n / 32
            o, nt = one(args, bpm, n)
            eo, en = 100 * (o / exp - 1), 100 * (nt / exp - 1)
            worst = max(worst, abs(eo), abs(en))
            print(f"{bpm:<7g} {n:>3} {exp:>11.4f} {o:>10.4f} {nt:>10.4f} {eo:>14.3f} {en:>14.3f}")
    print(f"worst_err_pct {worst:.3f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
