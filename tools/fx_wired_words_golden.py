#!/usr/bin/env python3
"""Golden vectors of the wired delay and compressor words, straight from the `sharc-fx` oracle.

    cargo build --release -p nord-sharc --bin sharc-fx
    python tools/fx_wired_words_golden.py target/sram/core2_sram.bin \\
        > crates/nord-core/src/fx/tests_wired_words_golden.rs

* delay `0x1206B0` with the ARM's ping-pong matrix (`kDlyMix` 32, `kDlyFbkAmt` 100) and the
  Band-pass feedback words, waveshaper off, level ratio 1, damping filter zero; every call gets
  random frames and random previous taps. Dumped per call: the four sends and the four all-pass
  states.
* compressor `0x120630` with the image row words, `kCmpAmt` 100 and the `kCmpResponse` 1
  attack / release pairs, over loud and quiet blocks.

Only scenario inputs and the oracle's outputs are written (derived values).
"""

from __future__ import annotations

import argparse
import random
import subprocess
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import fx_biquad_check as fb
import fx_model_delay as dm
import fx_oracle as fo
import fx_routine_models as rm

SEED = 485
DELAY_CALLS = 16
COMP_BLOCKS = 160
LOUD_BLOCKS = 16
MIX, FEEDBACK, AMOUNT = 32, 100, 100
#: ARM words at `kDlyFbkAmt` 100, Band-pass, synth unit (`tools/fx_delay_fb_words.py`)
BP_A1, BP_A2 = 0x3F7DDC72, 0xBF5F2249
#: `kCmpResponse` 1 attack / release left words (same tool)
FAST_ATTACK, FAST_RELEASE = 0x3CBA9680, 0x3B16D300
STATES = range(-5, -1)  # all-pass states of both channels
CTX = dm.CTX


def delay_context() -> dict[int, int]:
    """Context offsets -> words; every smoother starts at its target."""
    send, feedback = min(1.0, (MIX / 64.0) ** 2), FEEDBACK / 127.0
    ctx = {o: 0 for o in range(-0x20, 0x26)}
    pairs = {  # target offset -> (state offset, value)
        -0x1B: (-0x14, 0.0),  # g_in
        -0x1A: (-0x12, 0.0),  # ll
        -0x19: (-0x11, 0.0),  # rr
        -0x18: (-0x10, send / 2.0),  # xl
        -0x17: (-0xF, 0.0),  # xr
        -0x16: (-0xE, feedback),  # rl
        -0x15: (-0xD, 1.0),  # lr
    }
    for target, (state, v) in pairs.items():
        ctx[target] = ctx[state] = fb.bits(v)
    ctx[-0x13] = ctx[-0x14]
    ctx[-0xB] = ctx[-7] = BP_A1
    ctx[-0xA] = ctx[-6] = BP_A2
    ctx[0x24] = ctx[0x25] = fb.bits(1.0)  # level ratio pinned to 1
    ctx[6], ctx[0xF] = dm.TABLE, dm.OUT_ADDR
    return ctx


def delay_inputs(rng: random.Random) -> list[tuple[list[int], list[int]]]:
    """`(frames [l0 r0 l1 r1], previous taps [l0 r0 l1 r1])` per call."""
    words = lambda: [fb.bits(rng.uniform(-0.8, 0.8)) for _ in range(4)]  # noqa: E731
    return [(words(), words()) for _ in range(DELAY_CALLS)]


def delay_cases() -> tuple[list[dict[int, int]], set[int], list]:
    """Per-call memory fills and the addresses to dump."""
    inputs = delay_inputs(random.Random(SEED))
    cases = []
    for k, (frames, taps) in enumerate(inputs):
        mem = {}
        if k == 0:
            mem = {CTX + o: w for o, w in delay_context().items()}
            mem.update({0xC03D4: dm.BUF_A, 0xC03D5: dm.BUF_B, 0xC03D6: 0})
            mem.update({dm.OUT_ADDR + i: 0 for i in range(4)})
        mem.update({dm.IN_ADDR + i: w for i, w in enumerate(frames)})
        mem.update({CTX + 0x1D + i: w for i, w in enumerate(taps)})
        cases.append(mem)
    dumps = {dm.OUT_ADDR + i for i in range(4)} | {CTX + o for o in STATES}
    return cases, dumps, inputs


def run_delay(image: str, binary: Path) -> dict[str, list[int]]:  # pragma: no cover - firmware
    cases, dumps, inputs = delay_cases()
    rt = fo.Routine("delay", dm.PC, dm.END, dm.SETS, dm.delay_0x1206b0, dm.random_scenario)
    calls = fb.parse_dumps(fo.run_oracle(image, binary, rt, cases, dumps))
    return {
        "frames": [w for frames, _ in inputs for w in frames],
        "taps": [w for _, taps in inputs for w in taps],
        "sends": [c[dm.OUT_ADDR + i] for c in calls for i in range(4)],
        "states": [c[CTX + o] for c in calls for o in STATES],
    }


def comp_context() -> dict[int, int]:
    """The port's context for `kCmpAmt` 100 on the image row with the response 1 pairs."""
    u = AMOUNT / 127.0
    makeup, threshold = 1.0 + 5.72 * u * u, -36.0 * u
    ctx = {o: 0 for o in range(rm.LO_OFFSET, rm.HI_OFFSET + 1)}
    words = {
        -0x20: FAST_ATTACK, -0x1F: fb.bits(1.0),
        -0x1E: FAST_RELEASE, -0x1D: fb.bits(0.04),
        -0x1C: fb.bits(makeup), -0x1B: fb.bits(threshold),
        -0x1A: fb.bits(makeup), -0x19: fb.bits(threshold), -0x18: fb.bits(threshold),
        -0x17: fb.bits(0.75), -0x16: fb.bits(1.0),
        -0x15: 0x3C2AAAAA, -0x14: 0x37800000,
        -0x13: 4, -0x12: 6,
        -0x0D: (-31) & 0xFFFFFFFF, -0x0C: 31,
        -0x0B: fb.bits(6.0), -0x0A: fb.bits(1.0), -0x09: 0x3F7DA3C2,
    }  # fmt: skip
    ctx.update(words)
    return ctx


def comp_blocks(rng: random.Random) -> list[list[int]]:
    """A loud start and a long quiet tail: response 1 acts mainly on the release (the other
    element of the attack pair is 1.0 and leads the linked reduction on the way up)."""
    return [
        [fb.bits(rng.uniform(-1, 1) * (0.9 if b < LOUD_BLOCKS else 0.1)) for _ in range(8)]
        for b in range(COMP_BLOCKS)
    ]


def run_comp(image: str, binary: Path) -> dict[str, list[int]]:  # pragma: no cover - firmware
    blocks, ctx = comp_blocks(random.Random(SEED)), comp_context()
    args = rm.oracle_args(image, blocks[0], ctx)
    args[args.index("--calls") + 1] = str(len(blocks))
    for n, blk in enumerate(blocks):
        args += ["--fill", f"{n}:{rm.IN_ADDR:#x}=" + ",".join(f"{w:#x}" for w in blk)]
    run = subprocess.run([str(binary), *args], capture_output=True, text=True, check=True)
    calls = fb.parse_dumps(run.stdout)
    return {
        "context": [ctx[o] for o in range(rm.LO_OFFSET, rm.HI_OFFSET + 1)],
        "input": [w for blk in blocks for w in blk],
        "output": [c[rm.IN_ADDR + k] for c in calls for k in range(8)],
    }


def rust(delay: dict[str, list[int]], comp: dict[str, list[int]]) -> str:
    lines = [
        "//! Oracle (`sharc-fx`) golden vectors of the wired delay and compressor words.",
        "//!",
        "//! Derived values only, generated by",
        "//! `python tools/fx_wired_words_golden.py core2_sram.bin`.",
        "",
    ]
    for prefix, vectors in (("DLY", delay), ("CMP", comp)):
        for name, words in vectors.items():
            lines.append("#[rustfmt::skip]")
            lines.append(f"pub(super) const {prefix}_{name.upper()}: [u32; {len(words)}] = [")
            lines += [
                "    " + " ".join(f"{w:#010x}," for w in words[i : i + 8])
                for i in range(0, len(words), 8)
            ]
            lines.append("];")
    lines += [
        "",
        "#[test]",
        "fn golden_vectors_have_the_documented_shapes() {",
        f"    assert_eq!(DLY_SENDS.len(), {4 * DELAY_CALLS});",
        f"    assert_eq!(CMP_OUTPUT.len(), {8 * COMP_BLOCKS});",
        "    assert!(CMP_INPUT != CMP_OUTPUT);",
        "}",
        "",
    ]
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", help="FX core 2 flat SRAM image (tools/ns4_dsp_ldr.py --sram)")
    ap.add_argument("--binary", help="sharc-fx path")
    ns = ap.parse_args(argv)
    binary = fb.find_binary(ns.binary)
    sys.stdout.write(rust(run_delay(ns.image, binary), run_comp(ns.image, binary)))
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
