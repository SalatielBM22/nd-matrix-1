#!/usr/bin/env python3
"""A-PAN and TREM under the Master Clock: golden vectors (`fx-mod-types.md` s7.3).

With `kFx1ClkEnable` = 1 the ARM points the LFO position of the A-PAN (`0x122D93`) and TREM
(`0x122C39`) rows at the clock word and writes the multiplier `N` of the rate (the PUMP's 15
steps). This tool runs both routines in the `sharc-fx` oracle that way (pointer at an external
word that moves every call, `N` = 32) and prints `tests_mod1_clock_golden.rs`. Contexts are the
committed golden contexts of the two routines; derived values only.

    python tools/fx_mod1_clock.py FX_core2_sram.bin \\
        > crates/nord-core/src/fx/tests_mod1_clock_golden.rs
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

from fx_amp_types import bits, rust_array, test_signal

FX_DIR = Path(__file__).resolve().parent.parent / "crates" / "nord-core" / "src" / "fx"
IN_ADDR, CTX, CLOCK = 0xB1000, 0xB2040, 0xB6000
CALLS, N = 6, 32
#: `(name, pc, end, golden file, context constant, pointer, multiplier, block count)`: offsets
#: from the context pointer of the position pointer, `N` and the loop count.
ROUTINES = (
    ("PAN", 0x122D93, 0x122E1E, "tests_apan_golden.rs", "PAN_CTX_IN", -0x1B, -0x1A, -3),
    ("TREM", 0x122C39, 0x122D2B, "tests_allpass_golden.rs", "AP_CTX_IN", -0x1D, -0x1C, 4),
)


def clock_word(call: int) -> int:
    """The clock word read by `call`: uneven steps that sweep the LFO cycle at `N` = 32."""
    return (0x0123_4567 + call * 0x00A7_3001) & 0xFFFF_FFFF


def rust_words(path: Path, name: str) -> list[int]:
    """The words of `const <name>: [u32; ..]` in a golden Rust file."""
    body = re.search(rf"const {name}: \[u32; \d+\] = \[(.*?)\];", path.read_text(), re.S)
    if body is None:
        raise ValueError(f"{name} not found in {path}")
    return [int(w, 0) for w in re.findall(r"0x[0-9a-fA-F_]+", body.group(1))]


def context(words: list[int], pointer: int, multiplier: int, blocks: int) -> list[int]:
    """The golden context (from `I1 - 0x20`) with the clocked pointer, `N` and two blocks."""
    out = list(words)
    out[pointer + 0x20] = CLOCK
    out[multiplier + 0x20] = N
    out[blocks + 0x20] = 2
    return out


def cases(ctx: list[int], sig: list[int]) -> list[dict[int, int]]:
    """Per call: the context (first call only), the clock pair and 4 stereo frames."""
    out = []
    for call in range(CALLS):
        word = clock_word(call)
        mem = {IN_ADDR + k: sig[8 * call + k] for k in range(8)}
        # the right word of the pair differs: it must not reach the audio
        mem |= {CLOCK: word, CLOCK + 1: word ^ 0x5555_5555}
        if call == 0:
            mem |= {CTX - 0x20 + k: w for k, w in enumerate(ctx)}
        out.append(mem)
    return out


def oracle(image: str, binary: Path, routine: tuple):  # pragma: no cover - needs firmware
    """`(context, input words, output words)` of `CALLS` calls with the state carried."""
    import fx_biquad_check as fb
    import fx_oracle as fo

    name, pc, end, golden, const, pointer, multiplier, blocks = routine
    ctx = context(rust_words(FX_DIR / golden, const), pointer, multiplier, blocks)
    sig = [bits(x) for x in test_signal(CALLS, 0.5)][: 8 * CALLS]
    sets = {"I0": IN_ADDR, "I1": CTX, "M0": 0, "M2": 2, "M9": 1}
    rt = fo.Routine(name, pc, end, sets, lambda *a: None, lambda r: {})
    dumps = {IN_ADDR + k for k in range(8)}
    res = fb.parse_dumps(fo.run_oracle(image, binary, rt, cases(ctx, sig), dumps))
    return ctx, sig, [res[c][IN_ADDR + k] for c in range(CALLS) for k in range(8)]


def rust_golden(results: dict[str, tuple[list[int], list[int], list[int]]]) -> str:
    """The Rust golden file for `{routine name: (context, input words, output words)}`."""
    parts = [
        "//! Golden vectors of A-PAN and TREM under the Master Clock, recorded from the `sharc-fx`",
        "//! oracle by `python tools/fx_mod1_clock.py FX_core2_sram.bin`: the LFO position is an",
        "//! external word that moves every call, `N` = 32. Derived values only.",
        "",
        "/// The clock word of every call.",
        f"pub const CLOCK_WORDS: [u32; {CALLS}] = [",
        "    " + ", ".join(f"{clock_word(c):#010x}" for c in range(CALLS)) + ",",
        "];",
    ]
    for name, (ctx, sig, out) in results.items():
        parts += [
            rust_array(f"{name}_CTX", ctx, "Context from `I1 - 0x20`."),
            rust_array(f"{name}_IN", sig, "Input frames, 4 per call."),
            rust_array(f"{name}_OUT", out, "Oracle output frames."),
        ]
    parts += ["", "#[test]", "fn golden_vectors_hold_four_frames_per_call_and_are_not_dry() {"]
    for name in results:
        parts += [
            f"    assert_eq!({name}_IN.len(), 8 * CLOCK_WORDS.len());",
            f"    assert_eq!({name}_OUT.len(), {name}_IN.len());",
            f"    assert!({name}_OUT != {name}_IN && !{name}_CTX.is_empty());",
        ]
    parts += ["}"]
    return "\n".join(parts) + "\n"


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("fx_core2", help="FX core 2 flat SRAM image")
    ap.add_argument("--binary", type=Path, default=Path("target/release/sharc-fx"))
    ns = ap.parse_args(argv)
    results = {r[0]: oracle(ns.fx_core2, ns.binary, r) for r in ROUTINES}
    sys.stdout.write(rust_golden(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
