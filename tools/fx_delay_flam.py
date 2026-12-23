#!/usr/bin/env python3
"""The delay feedback effect `FLAM` (`kDlyFbFxType` 8 and 9) from the booted ARM, and its check.

The delay unit installs a second stage record after the delay, on the same buffer: routine
`0x123A3E`, called on a synth unit (4 frames per call) and on a piano unit (2 frames per call).
The first channel goes into a 16-bit line, two frames per word, and comes back out of the same
channel after one tap. The other channel passes untouched. No feedback, no mix.

`words` prints the state words the ARM writes for both types; `compare` runs the synth routine
alone on the live oracle and compares it with `model`. The method and the numbers are in
`docs/research/fx-delay-flam.md`.

    uv run --with unicorn python -I tools/fx_delay_flam.py words CODE SRAM --unit 0
    uv run --with unicorn --with numpy python -I tools/fx_delay_flam.py compare CODE SRAM
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from fx_delay_rig import (
    DLY_DRY,
    alone,
    as_f32,
    boot_words,
    delay_edits,
    relative_rms,
    run_oracle,
    stored,
    word_f32,
)

ROUTINE = 0x123A3E
STATE = {0: 0xC261A, 4: 0xC2644}  # state pointer of the effect record
TYPES = (8, 9)
FRAMES_PER_WORD = 2
# Delay in unit frames of types 8 and 9: a synth unit at 86,805 Hz, a piano unit at 43,402 Hz.
FRAMES = {0: (3590, 7182), 4: (1794, 3590)}
# `c[-25 .. -20]`: dry of the two channels, line input of the two, wet of the two.
GAINS = (0.0, 1.0, 1.0, 0.0, 1.0, 0.0)
LINE = 0xB9000  # a region the harness leaves alone


def delay_frames(word: int) -> int:
    """Delay of the tap offset `c[-32]`: the word just written is one behind the write pointer."""
    return (-(word - (1 << 32)) - 1) * FRAMES_PER_WORD


def model(first: list[float], delay_type: int) -> list[float]:
    """The first channel of a synth unit: `first` late by the type's delay, through the line."""
    late = FRAMES[0][delay_type & 1]
    return [0.0] * min(late, len(first)) + [stored(x) for x in first[: max(len(first) - late, 0)]]


def words_report(rig, ns) -> int:  # pragma: no cover - needs the booted firmware
    """The words of each type on a freshly installed stage: the ARM writes them at install time,
    and writes none that the boot script already holds."""
    state, failed = STATE[ns.unit], 0
    boot = boot_words(ns.boot_words.read_text(), state)
    for delay_type in TYPES:
        e = delay_edits(rig, ns.unit, delay_type)

        def local() -> dict[int, int]:
            both = {**boot, **e.words}
            return {a - state: w for a, w in both.items() if -0x20 <= a - state < -0x13}

        e.set("kDlyMix", 64)
        e.set("kDlyFbkAmt", 0)
        first = local()
        for name, value in (("kDlyFbkAmt", 127), ("kDlyMix", 127)):
            e.set(name, value)
        fixed = local() == first
        frames = delay_frames(first[-32])
        gains = tuple(word_f32(first.get(o, 0)) for o in range(-25, -19))
        ok = fixed and frames == FRAMES[ns.unit][delay_type & 1] and gains == GAINS
        failed += not ok
        written = "the ARM" if state - 32 in e.words else "the boot script"
        print(
            f"unit {ns.unit} type {delay_type}: {frames} frames from {written}, "
            f"gains c[-25..-20] {gains}, unchanged by feedback and mix: {fixed}"
        )
    return failed


def compare(rig, ns) -> int:  # pragma: no cover - needs the booted firmware and the oracle
    """The synth routine alone on the pass input, against `model`."""
    import fx_oracle_live as live
    import numpy as np

    state = STATE[0]
    boot = boot_words(ns.boot_words.read_text(), state)
    lead, noise, total = 12_000, 6_000, 30_000
    rng = np.random.default_rng(3)
    sig = np.zeros((lead + total, 2), np.float32)
    sig[lead : lead + noise] = rng.uniform(-0.5, 0.5, (noise, 2))

    def run(delay_type: int, chained: list[tuple[int, int]] | None = None):
        e = delay_edits(rig, 0, delay_type)
        e.set("kDlyMix", 64)
        words = live.null_chain() + [(live.MASTER, live.F_ONE), *sorted(boot.items())]
        words += sorted(e.words.items()) + [(state - 31, LINE), (state - 30, LINE)]
        words += alone(ROUTINE, state) if chained is None else chained
        return run_oracle(ns, words, sig)[lead : lead + total]

    # Behind the delay record, with and without the delay's dry gain.
    peaks = [float(np.abs(run(8, extra)).max()) for extra in ([], [(DLY_DRY, live.f32(0.0))])]
    print(
        f"behind the delay record: peak {peaks[0]:.5f}, with the delay's dry gain 0 {peaks[1]:.5f}"
    )
    if peaks[1] != 0.0 or peaks[0] == 0.0:
        return 1
    x, worst = sig[lead : lead + total], 0.0
    out = {t: run(t) for t in TYPES}
    # The second channel is a wire: its level is the gain of the harness path. That gain splits into
    # one before the record and one after it, and the split decides the line's rounding.
    gain = float(np.median(out[8][:noise, 1] / x[:noise, 1]))

    def error(pre: float, delay_type: int) -> float:
        left = model((x[:, 0] * np.float32(pre)).tolist(), delay_type)
        got = [v * as_f32(gain / pre) for v in left]
        return relative_rms(got, out[delay_type][:, 0].tolist())

    pre = min((as_f32(1 - k * 1e-6) for k in range(-4, 25, 2)), key=lambda p: error(p, 8))
    second = (x[:, 1] * np.float32(gain)).tolist()
    for delay_type in TYPES:
        through = relative_rms(second, out[delay_type][:, 1].tolist())
        delayed = error(pre, delay_type)
        worst = max(worst, delayed, through)
        print(
            f"type {delay_type}: residual {delayed:.1e} on the delayed channel, "
            f"{through:.1e} on the other"
        )
    return 0 if worst < ns.limit else 1


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("command", choices=("words", "compare"))
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--params", type=Path, default=Path("docs/research/arm-edit-params.csv"))
    ap.add_argument("--unit", type=int, default=0, choices=sorted(STATE))
    ap.add_argument("--image", type=Path, default=Path("target/sram/core1_sram.bin"))
    ap.add_argument("--boot-words", type=Path, default=Path("target/bulk/fx_core1.script"))
    ap.add_argument("--sharc", type=Path, default=Path("target/release/sharc-fxlive"))
    ap.add_argument("--limit", type=float, default=2e-4, help="largest residual that passes")
    ns = ap.parse_args(argv)
    import fx_enable

    rig = fx_enable.Rig(ns.code, ns.sram, ns.cache, ns.params)
    if ns.command == "compare":
        return compare(rig, ns)
    return 1 if words_report(rig, ns) else 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
