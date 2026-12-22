#!/usr/bin/env python3
"""Golden vectors of the Amp drive a layer with no amp model runs (`0x12500A`).

`kAmpTypeNew` 0 (off), 8 (LP24) and 9 (HP24) install the routine `0x12500A` on the synth and piano
units (the organ unit installs the same instructions as `0x125371`, also for type 7), and
`kAmpDrive` writes its target word. This tool calls its FX core 2 copy `0x124696` (byte identical)
in the `sharc-fx` oracle with the words the ARM sends at boot and the shaper tables of the FX
core 1 image, and prints `tests_fw_clean_drive_golden.rs` (`fx/fw_clean_drive.rs`). Derived values
only: the seeded test signal and the oracle output.

    python tools/fx_clean_drive.py FX_core1_sram.bin FX_core2_sram.bin \\
        > crates/nord-core/src/fx/tests_fw_clean_drive_golden.rs

Evidence: `docs/research/fx-clean-drive.md`.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

from fx_amp_types import bits, rust_array, test_signal

#: Entry and `RTS` of the FX core 2 copy of the routine (core 1: `0x12500A`).
ENTRY, END = 0x124696, 0x12478B
#: `I1` of the synth unit 0 instance (the word the type switch writes to `DM(0xC1A9F)`).
CTX_BASE = 0xB04D8
IN_ADDR = 0xB1000
CALLS = 24
#: Shaper table (1025 words around its centre `0xC06E8`), then the gain tables `A` and `B`.
TABLES = (0xC04E8, 0x503)


def context(target: float, start: float, loops: int) -> dict[int, int]:
    """Context words by address: ARM boot words, image words and the state at `start`.

    `loops` is the block count word `c[-0xB]`: 2 (4 frames) on synth units, 1 (2 frames) on the
    piano and organ units.
    """
    words = {
        -0x20: bits(target),
        -0x1F: bits(start),
        -0x1E: bits(start),
        -0x1D: 0x000C08E9,  # drive gain table A
        -0x1C: 0x000C096A,  # drive gain table B
        -0x15: 0x3F7FFFFE,  # shaper input bound
        -0x14: 0x000C06E8,  # shaper table centre
        -0x11: bits(3.0),  # shaper output bound
        -0x10: bits(128.0),  # G1 scale
        -0x0F: bits(16.0),  # G2 slope
        -0x0E: bits(8.0),  # G2 offset
        -0x0B: loops,
    }
    for state in range(-0x1B, -0x17):
        words[state] = 0
    return {CTX_BASE + off: w for off, w in words.items()}


#: `(name, target, start, loops, signal amplitude)`: a settled synth setting, the smoother ramping
#: from 0 to the top of the knob, and the two-frame block of the piano and organ units.
CASES = (
    ("SETTLED", 64 / 127, 64 / 127, 2, 0.5),
    ("RAMP", 1.0, 0.0, 2, 0.2),
    ("PIANO", 100 / 127, 100 / 127, 1, 0.9),
)


def inputs(loops: int, amp: float) -> list[int]:
    """The input words of all calls: `4 * loops` words (two frames per loop) per call."""
    return [bits(x) for x in test_signal(CALLS * loops // 2, amp)]


def tables(core1: str, binary: Path) -> dict[int, int]:  # pragma: no cover - needs firmware
    """The table words of the FX core 1 image (booted, no routine run)."""
    first, count = TABLES
    args = [str(binary), core1, "--call", "0x12500A", "--until", "0x12500c", "--max", "5"]
    run = subprocess.run(
        [*args, "--dump", f"{first:#x}:{count}"], capture_output=True, text=True, check=True
    )
    rows = (line.split() for line in run.stdout.splitlines() if line.startswith("dump "))
    return {int(r[1], 16): int(r[2], 16) for r in rows}


def oracle(image: str, static: dict[int, int], binary: Path, case: tuple):  # pragma: no cover
    """`(input words, output words)` of `CALLS` consecutive calls."""
    import fx_biquad_check as fb
    import fx_oracle as fo

    _, target, start, loops, amp = case
    per_call = 4 * loops
    sig = inputs(loops, amp)
    cases = [{IN_ADDR + k: sig[c * per_call + k] for k in range(per_call)} for c in range(CALLS)]
    sets = {"I0": IN_ADDR, "I1": CTX_BASE, "M0": 0, "M2": 2}
    words = static | context(target, start, loops)
    rt = fo.Routine("clean", ENTRY, END, sets, lambda *a: None, lambda r: {}, words)
    dumps = {IN_ADDR + k for k in range(per_call)}
    res = fb.parse_dumps(fo.run_oracle(image, binary, rt, cases, dumps))
    return sig, [res[c][IN_ADDR + k] for c in range(CALLS) for k in range(per_call)]


def rust_golden(results: dict[str, tuple[list[int], list[int]]]) -> str:
    """The Rust golden file for `{case name: (input words, output words)}`."""
    parts = [
        "//! Golden vectors of the Amp drive `0x12500A` (`fw_clean_drive.rs`), recorded from the",
        "//! `sharc-fx` oracle (the FX core 2 copy `0x124696`) by",
        "//! `python tools/fx_clean_drive.py FX_core1_sram.bin FX_core2_sram.bin`. Derived values",
        "//! only: the seeded test signal and the oracle output.",
        "",
    ]
    for name, target, start, loops, _ in CASES:
        sig, out = results[name]
        what = f"target {target:.4f}, state from {start:.4f}, {4 * loops // 2} frames per call"
        parts += [
            rust_array(f"{name}_IN", sig, f"{what}: input."),
            rust_array(f"{name}_OUT", out, "Oracle output words of every call."),
            "",
        ]
    parts += ["#[test]", "fn golden_vectors_hold_whole_stereo_frames_and_differ_from_the_input() {"]
    for name, *_ in CASES:
        parts += [
            f"    assert_eq!({name}_OUT.len(), {name}_IN.len());",
            f"    assert_eq!({name}_IN.len() % 2, 0);",
            f"    assert!({name}_OUT != {name}_IN);",
        ]
    parts += ["}"]
    return "\n".join(parts) + "\n"


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("fx_core1", help="FX core 1 flat SRAM image (the tables)")
    ap.add_argument("fx_core2", help="FX core 2 flat SRAM image (the routine copy)")
    ap.add_argument("--binary", type=Path, default=Path("target/release/sharc-fx"))
    ns = ap.parse_args(argv)
    static = tables(ns.fx_core1, ns.binary)
    results = {case[0]: oracle(ns.fx_core2, static, ns.binary, case) for case in CASES}
    sys.stdout.write(rust_golden(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
