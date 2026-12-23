#!/usr/bin/env python3
"""How often the firmware calls the A-Pan, Tremolo and Mod 2 routines, on the SHARC oracle.

A stage call processes `2 x block count` frames; the count is 1 on the piano and organ unit rows
and 2 on the synth rows (`fx_mod1_call_count.py counts`). `advance` prints how far every LFO
phase word moves per call at both counts. `null` compares the native port making one call per 2
frames (`FirmwareFx::mod_call_rate`) with the oracle at block count 1: the oracle processes the
first 2 frames of every 4 frame pass, so the port gets exactly that sub-stream. The second
column is the same comparison for the default 4 frame calls at block count 2.
Method and results: `docs/research/fx-mod-call-rate.md`.

    python tools/fx_mod_call_rate.py advance target/sram/core1_sram.bin
    python tools/fx_mod_call_rate.py null target/sram/core1_sram.bin

Needs `cargo build --release -p nord-sharc --bin sharc-fxlive` and
`cargo build --release -p nord-tools --bin fx_live_install --bin fx_live_native`. Only derived
numbers are printed; no firmware or audio content.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fx_oracle_live as live

#: (slot, type, block count offset, phase word offset), offsets from `I1`
STAGES = (
    (1, 0, -3, -31), (1, 1, -3, -31), (1, 2, 4, -31), (1, 3, 4, -31),
    (2, 0, 27, -23), (2, 1, 4, -31), (2, 2, 2, -19), (2, 3, 2, -19), (2, 4, 9, -24),
    (2, 5, 2, -24), (2, 6, 20, -25), (2, 7, 20, -25), (2, 8, 17, -8), (2, 9, 17, -8),
    (2, 10, 33, -10), (2, 11, 33, -10),
)  # fmt: skip
#: words below `I1` and in total that `advance` dumps
BELOW, WORDS = 0x48, 144
RATE, AMOUNT = 64, 64
#: silence before the noise and noise length of `null`, in oracle frames
LEAD, FRAMES = 4 * 3000, 4 * 8000


def phase_advance(dumps: list[list[int]], offset: int) -> int:
    """Per call advance of the word at `offset`, from dumps after `n`, `n + 1`, `n + 2` calls."""
    a, b, c = (d[BELOW + offset] for d in dumps)
    first, second = (b - a) & 0xFFFF_FFFF, (c - b) & 0xFFFF_FFFF
    if first != second:
        raise ValueError(f"the word at {offset} does not advance by a constant")
    return first


def call_frames(x: np.ndarray) -> np.ndarray:
    """Frames 0 and 1 of every 4 frame pass: what a routine with block count 1 processes."""
    return x[: len(x) // 4 * 4].reshape(-1, 4, x.shape[1])[:, :2].reshape(-1, x.shape[1])


def null_db(oracle: np.ndarray, native: np.ndarray) -> float:
    """Residual of `oracle - g native` over `g native` with the fitted gain `g`, in dB."""
    x, y = oracle.astype(np.float64).ravel(), native.astype(np.float64).ravel()
    g = float(np.dot(x, y) / np.dot(y, y))
    rest = np.sqrt(np.mean((x - g * y) ** 2))
    return float(20.0 * np.log10(max(rest, 1e-30) / np.sqrt(np.mean((g * y) ** 2))))


def install(rel: Path, slot: int, ty: int, count_offset: int, count: int) -> list[tuple[int, int]]:
    """Oracle words of the port's stage with the block count word set to `count`."""
    lines = subprocess.run(
        [str(rel / "fx_live_install"), str(slot), str(ty), str(RATE), str(AMOUNT)],
        capture_output=True, text=True, check=True,
    ).stdout.splitlines()  # fmt: skip
    pc = int(lines[0].split()[1], 16)
    words = [(int(a, 16), int(w, 16)) for a, w in (ln.split() for ln in lines[1:])]
    words += live.install(pc, live.CHOR_I1)
    at = live.CHOR_I1 + count_offset
    if not any(a == at for a, _ in words):
        raise ValueError(f"slot {slot} type {ty}: the block count word is not in the install")
    return [(a, count if a == at else v) for a, v in words]


def oracle(args: argparse.Namespace, work: Path, passes: int, extra: list[str]) -> str:
    cmd = [
        str(args.release / "sharc-fxlive"), args.image, "--core", "1", "--passes", str(passes),
        "--in-wav", str(work / "in.wav"), "--script-flat", str(work / "w.script"), *extra,
    ]  # fmt: skip
    return subprocess.run(cmd, capture_output=True, text=True, check=True).stdout


def cmd_advance(args: argparse.Namespace) -> int:
    work = Path(tempfile.mkdtemp(prefix="modrate_"))
    live.write_wav(work / "in.wav", np.zeros((400, 2), np.float32))
    print("slot type  advance per call, count 1  count 2")
    for slot, ty, count_offset, phase in STAGES:
        found = []
        for count in (1, 2):
            words = install(args.release, slot, ty, count_offset, count)
            (work / "w.script").write_text(live.script_text(words))
            dumps = []
            for passes in (60, 61, 62):
                dump = ["--dump", f"{live.CHOR_I1 - BELOW:#x}:{WORDS}"]
                line = next(
                    ln for ln in oracle(args, work, passes, dump).splitlines()
                    if ln.startswith("DM(")
                )  # fmt: skip
                dumps.append([int(v, 16) for v in line.split(":", 1)[1].split()])
            found.append(phase_advance(dumps, phase))
        print(f"{slot:4} {ty:4}  {found[0]:#010x}                {found[1]:#010x}")
    return 0


def one_null(args: argparse.Namespace, work: Path, stage: tuple[int, ...], short: bool) -> float:
    """Null of the port against the oracle: 2 frame calls at block count 1, or 4 at count 2."""
    slot, ty, count_offset, _ = stage
    words = install(args.release, slot, ty, count_offset, 1 if short else 2)
    (work / "w.script").write_text(live.script_text(words))
    passes = (LEAD + FRAMES) // 4
    oracle(args, work, passes, ["--wav", str(work / "oracle.wav")])
    subprocess.run(
        [str(args.release / "fx_live_native"), f"mod{slot}",
         str(work / ("sub.wav" if short else "in.wav")), str(work / "native.wav"),
         "--ty", str(ty), "--rate", str(RATE), "--amount", str(AMOUNT),
         *(["--mod-call-rate"] if short else [])],
        capture_output=True, check=True,
    )  # fmt: skip
    want = live.read_wav(work / "oracle.wav")
    got = live.read_wav(work / "native.wav")
    # the port releases a call one call later, the oracle works in place
    latency, skip = (2, LEAD // 2) if short else (4, LEAD)
    if short:
        want = call_frames(want)
    return null_db(want[skip:-latency], got[skip + latency : len(want)])


def cmd_null(args: argparse.Namespace) -> int:
    work = Path(tempfile.mkdtemp(prefix="modrate_"))
    x = (0.2 * np.random.default_rng(3).standard_normal((LEAD + FRAMES, 2))).astype(np.float32)
    x[:LEAD] = 0
    live.write_wav(work / "in.wav", x)
    live.write_wav(work / "sub.wav", call_frames(x))
    print("slot type  null dB: 2 frame port / count 1   4 frame port / count 2")
    for stage in STAGES:
        short, long = (one_null(args, work, stage, s) for s in (True, False))
        print(f"{stage[0]:4} {stage[1]:4}  {short:25.1f}   {long:22.1f}")
    return 0


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("command", choices=("advance", "null"))
    ap.add_argument("image", help="FX Core 1 flat SRAM image (ns4_dsp_ldr.py --sram)")
    ap.add_argument("--release", type=Path, default=live.REPO / "target" / "release")
    args = ap.parse_args(argv)
    return cmd_advance(args) if args.command == "advance" else cmd_null(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
