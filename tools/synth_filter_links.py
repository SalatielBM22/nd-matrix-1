#!/usr/bin/env python3
"""Synth filter links B and C in the ORG core 2 pass (SHARC oracle probes).

**B, resonance position (`W28 = DM(0xC2926)`).** The ARM writes `kFltRes` as the float word
`w = knob / 127 - 0.5` into the layer common block word 7 (`DM(0xE02EF)`, layer A). The pass
smooths it with `w10 <- 0.995 w10 + 0.005 target` once per pass and turns it into the table position
`idx(n) = 64 + 128 w (1 - 0.995^(n + 1))` at pass `n`. The value read after 60 passes
(`64 + 33.25 w`, `docs/research/synth-filter-type-corners.md`) is the transient `n = 59`
(`128 (1 - 0.995^60) = 33.25`); the settled position is `128 knob / 127`. `res` prints both.

**C, stage calls per pass.** `calls` pokes the stage address into the 16 slot records
`DM(0xC0B8C + 38 k)` and counts, with `sharc-org --trace PC:PC`, how often the stage entry runs in
one pass once the real ARM load stream has settled (`docs/research/org-system-run.md`).

    cargo build --release -p nord-sharc
    uv run python tools/ns4_dsp_ldr.py target/DSP/dsp_image_2_ORG.bin --sram DIR
    NS4_ORG_IMAGE=DIR/core2_sram.bin python tools/synth_filter_links.py res
    NS4_ORG_IMAGE=DIR/core2_sram.bin python tools/synth_filter_links.py calls --script flat.script
"""

from __future__ import annotations

import argparse
import csv
import math
import re
import struct
import subprocess
import sys
from fractions import Fraction

import synth_adr_oracle as adr
from synth_cutoff_note_probe import knob_word, voice_word

W28_ADDRESS = 0xC2926
STRIP_WORD9_ADDRESS = 0xE0009  # strip 0 word 9, the smoothed resonance word
COMMON_RES_WORD = 0x2E9 + 6  # layer A common word 7
# VERIFIED (listing 0x1260BC..0x1261CC, docs/research/synth-stage-equations.md s4): the strip word
# smoother `w <- 0.995 w + 0.005 target`, run once per pass; measured in `res_trace` (error < 0.02).
SMOOTHER_POLE = 0.995
SMOOTHER_GAIN = 0.005
# VERIFIED (run, `res_trace`): the table position of the settled word is `128 w` above the centre.
POSITION_SPAN, POSITION_CENTRE = 128.0, 64.0
# VERIFIED (run, `docs/research/synth-filter-links.md` s3): slot records and call counts.
SLOT_STRIDE, SLOT_STAGE_WORD, SLOTS = 38, 0xC0B8C, 16
STAGES = {
    "LP12 0x1253BD": 0x1253BD,
    "LP24 0x12566E": 0x12566E,
    "Ladder24 0x12549D": 0x12549D,
    "type3 0x1257B2": 0x1257B2,
    "BP 0x125913": 0x125913,
    "HP 0x125A50": 0x125A50,
}


def res_word(knob: int) -> int:
    """The ARM word of `kFltRes`: float32 `-0.5 + knob / 127`."""
    return struct.unpack("<I", struct.pack("<f", -0.5 + knob / 127.0))[0]


def position(word: int) -> float:
    """Table position `idx + fraction` of a `W28` word."""
    return (word >> 24) + (word & 0xFFFFFF) / float(1 << 24)


def settled_position(knob: int) -> float:
    """Settled table position of the resonance word: `128 knob / 127`."""
    return POSITION_CENTRE + POSITION_SPAN * (knob / 127.0 - 0.5)


def position_after(knob: int, n: int) -> float:
    """Table position read after pass `n` (0-based): the smoother has run `n + 1` times."""
    w = knob / 127.0 - 0.5
    return POSITION_CENTRE + POSITION_SPAN * w * (1.0 - SMOOTHER_POLE ** (n + 1))


def res_trace(org: str, image: str, knob: int, passes: int) -> list[float]:
    """`W28` position after every pass for one resonance knob with a sounding voice (note 60)."""
    msgs = [(0, 3, knob_word(80)), (0, 0x2E9, knob_word(80)), (0, COMMON_RES_WORD, res_word(knob))]
    rows = adr.run_script(
        org,
        image,
        passes,
        msgs=msgs,
        pre={adr.CONTROLLER: voice_word(60)},
        bufs=[f"{W28_ADDRESS:#x}:1"],
    )
    return [position(rows[(p, 0)][0]) for p in range(passes)]


def f32(x: float) -> float:
    """Rounds `x` to a float32 (the SHARC ALU word)."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


def trunc_f32(x: float) -> float:
    """Rounds `x` toward zero to a float32 (the store of a 40-bit register to a 32-bit DM word)."""
    f = f32(x)
    if f != x and abs(f) > abs(x):
        f = struct.unpack(
            "<f", struct.pack("<I", struct.unpack("<I", struct.pack("<f", f))[0] - 1)
        )[0]
    return f


def round_bits(x: Fraction, bits: int) -> Fraction:
    """Rounds `x` to `bits` significant bits, nearest even (the SHARC 40-bit float: 32 bits)."""
    if x == 0:
        return x
    sign, mag = (-1 if x < 0 else 1), abs(x)
    e = mag.numerator.bit_length() - mag.denominator.bit_length()
    if Fraction(2) ** e > mag:
        e -= 1
    q = mag / Fraction(2) ** (e - bits + 1)
    n = math.floor(q)
    if q - n > Fraction(1, 2) or (q - n == Fraction(1, 2) and n % 2):
        n += 1
    return sign * n * Fraction(2) ** (e - bits + 1)


def smoother_pass(w: float, target: float) -> float:
    """One pass of the firmware MAC (listing `0x1260BC..`: `F0 = F0 * F12`, `F1 = F1 * F14`,
    `F0 = F0 + F1`, then `DM = R0`). Registers are 40-bit extended floats (32-bit significand);
    the store to the 32-bit DM word drops the low byte, i.e. truncates toward zero."""
    pole, gain = Fraction(f32(SMOOTHER_POLE)), Fraction(f32(SMOOTHER_GAIN))
    p = round_bits(Fraction(w) * pole, 32)
    q = round_bits(Fraction(target) * gain, 32)
    return trunc_f32(float(round_bits(p + q, 32)))


def w28_word(w: float) -> int:
    """`W28 = FIX((w + 0.5) * 0.5 * 2^32)`: the 40-bit sum, then round to nearest even."""
    v = round_bits(Fraction(w) + Fraction(1, 2), 32) * 2**31
    n = math.floor(v)
    if v - n > Fraction(1, 2) or (v - n == Fraction(1, 2) and n % 2):
        n += 1
    return n


def knob_float(knob: int) -> float:
    """The target the ARM writes for a resonance knob: `knob / 127 - 0.5`."""
    return -0.5 + knob / 127.0


def step_model_words(first: int, second: int, at: int, passes: int) -> list[tuple[int, int]]:
    """`(strip word 9 bits, W28 word)` after each pass of a knob step, from the decoded MAC.

    The word starts at 0 (position 64), the target is `first` before pass `at` and `second` from
    pass `at`. VERIFIED: bit-equal to the oracle on all 1800 passes of `STEP_CASES`."""
    w, out = 0.0, []
    for n in range(passes):
        t = f32(knob_float(second if n >= at else first))
        w = smoother_pass(w, t)
        out.append((struct.unpack("<I", struct.pack("<f", w))[0], w28_word(w)))
    return out


def step_model(first: int, second: int, at: int, passes: int) -> list[float]:
    """`W28` position after each pass of a knob step (`step_model_words`)."""
    return [position(word) for _, word in step_model_words(first, second, at, passes)]


def step_trace(
    org: str, image: str, first: int, second: int, at: int, passes: int
) -> list[tuple[int, int]]:
    """`(strip word 9, W28)` words after every pass when the knob moves `first -> second`."""
    msgs = [(0, 3, knob_word(80)), (0, 0x2E9, knob_word(80)), (0, COMMON_RES_WORD, res_word(first))]
    msgs.append((at, COMMON_RES_WORD, res_word(second)))
    rows = adr.run_script(
        org,
        image,
        passes,
        msgs=msgs,
        pre={adr.CONTROLLER: voice_word(60)},
        bufs=[f"{W28_ADDRESS:#x}:1", f"{STRIP_WORD9_ADDRESS:#x}:1"],
    )
    return [(rows[(p, 1)][0], rows[(p, 0)][0]) for p in range(passes)]


# VERIFIED (run, `res-step`): the three knob moves recorded in `data/synth-res-step.csv`.
STEP_CASES = ((20, 110), (110, 20), (64, 127))
STEP_AT, STEP_PASSES = 100, 600


def slot_pokes(stage: int, pass_no: int = 44) -> list[str]:
    """`--msg` arguments that write `stage` into the 16 slot records before pass `pass_no`."""
    out = []
    for k in range(SLOTS):
        out += ["--msg", f"{pass_no}:{SLOT_STAGE_WORD + SLOT_STRIDE * k:#x}={stage:#x}"]
    return out


PASS_RX = re.compile(r"^pass (\d+): (\d+) steps")
TRACE_RX = re.compile(r"^\s+trace pc ([0-9a-f]+)")


def count_calls(text: str, pc: int) -> dict[int, tuple[int, int]]:
    """`{pass: (steps, entry hits)}` from a `sharc-org --trace PC:PC` report."""
    out: dict[int, tuple[int, int]] = {}
    cur = -1
    for line in text.splitlines():
        m = PASS_RX.match(line)
        if m:
            cur = int(m.group(1))
            out[cur] = (int(m.group(2)), 0)
            continue
        m = TRACE_RX.match(line)
        if m and cur >= 0 and int(m.group(1), 16) == pc:
            steps, hits = out[cur]
            out[cur] = (steps, hits + 1)
    return out


def calls_command(sharc_org: str, image: str, script: str, stage: int, passes: int) -> list[str]:
    """Command: the real load stream with every slot set to `stage`, tracing the stage entry."""
    cmd = [sharc_org, image, "--dev", "0x282c0380=1", "--dev", "0x3108d008=5"]
    cmd += ["--pre", "0x3e021=1", "--passes", str(passes), "--msg-base", "0"]
    cmd += ["--msg-script", script, *slot_pokes(stage)]
    cmd += ["--trace", f"{stage:#x}:{stage:#x}:100000"]
    return cmd


def write_csv(path: str | None, header: list[str], rows: list[list[object]]) -> None:
    """Writes `rows` under `header` when `path` is given (derived numbers only)."""
    if not path:
        return
    with open(path, "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh, lineterminator="\n")
        w.writerow(header)
        w.writerows(rows)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the firmware image
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("what", choices=("res", "res-step", "calls"))
    ap.add_argument("--script", default="flat.script")
    ap.add_argument("--passes", type=int, default=1500)
    ap.add_argument("--csv", help="also write the table as CSV")
    ns = ap.parse_args(argv)
    org, image = adr.default_paths()
    if ns.what == "res":
        print("knob  n=59 oracle model | n=1499 oracle model | settled")
        rows: list[list[object]] = []
        for knob in (0, 32, 64, 96, 107, 127):
            t = res_trace(org, image, knob, ns.passes)
            last = ns.passes - 1
            print(
                f"{knob:4d} {t[59]:8.3f} {position_after(knob, 59):8.3f} | "
                f"{t[-1]:8.3f} {position_after(knob, last):8.3f} | {settled_position(knob):8.3f}"
            )
            rows.append(
                [knob, f"{t[59]:.3f}", f"{position_after(knob, 59):.3f}", f"{t[-1]:.3f}"]
                + [f"{position_after(knob, last):.3f}", f"{settled_position(knob):.3f}"]
            )
        head = ["knob", "oracle_n59", "model_n59", f"oracle_n{ns.passes - 1}"]
        write_csv(ns.csv, [*head, f"model_n{ns.passes - 1}", "settled"], rows)
        return 0
    if ns.what == "res-step":
        rows = []
        for first, second in STEP_CASES:
            got = step_trace(org, image, first, second, STEP_AT, STEP_PASSES)
            want = step_model_words(first, second, STEP_AT, STEP_PASSES)
            bad = sum(g != m for g, m in zip(got, want, strict=True))
            print(f"{first:4d} -> {second:4d}: {bad} of {len(got)} passes differ (word 9, W28)")
            rows += [
                [first, second, n, f"{w:#010x}", f"{position(w):.7f}", f"{position(m[1]):.7f}"]
                + [f"{w9:#010x}", f"{m[0]:#010x}"]
                for n, ((w9, w), m) in enumerate(zip(got, want, strict=True))
            ]
        head = ["first", "second", "pass", "oracle_word", "oracle_pos", "model_pos"]
        write_csv(ns.csv, [*head, "oracle_w9", "model_w9"], rows)
        return 0
    print("stage            steps/pass  calls/pass")
    out: list[list[object]] = []
    for name, pc in STAGES.items():
        text = subprocess.run(
            calls_command(org, image, ns.script, pc, 60), capture_output=True, text=True
        ).stdout
        steps, hits = count_calls(text, pc)[59]
        print(f"{name:18s} {steps:6d} {hits:6d}")
        out.append([name, f"{pc:#x}", steps, hits])
    write_csv(ns.csv, ["stage", "entry", "steps_per_pass", "calls_per_pass"], out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
