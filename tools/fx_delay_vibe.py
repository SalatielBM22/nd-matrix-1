#!/usr/bin/env python3
"""The delay feedback effect `VIBE` of the booted firmware (`kDlyFbFxType` 4 and 5).

`words` checks the words of the effect record of one unit: the LFO step and channel offset of
each type, the depth at every `kDlyFbkAmt`, and the static words of the boot script. `compare`
runs the routine `0x124562` alone on the live oracle with noise (synth unit words) and compares
its output with the model of `fx/fw_delay_vibe.rs`; it also runs it behind the delay record, to
show that it takes the delay output, dry included.

    A="target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin"
    uv run --with unicorn python -I tools/fx_delay_vibe.py words $A --unit 0
    uv run --with unicorn --with numpy python -I tools/fx_delay_vibe.py compare $A

`--cache target/settled.snap` reuses the boot; `compare` reads `--image`, `--boot-words` and
`--sharc`. Unit 0 is a synth unit, unit 4 a piano unit. Output is offsets, levels and the derived
words only (D20).
"""

from __future__ import annotations

import argparse
import math
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from fx_delay_rig import DLY_DRY, alone, as_f32, boot_words, delay_edits, run_oracle, word_f32

ROUTINE = 0x124562  # both units
STATE = {0: 0xC2368, 4: 0xC23BC}  # state pointer of the effect record
TYPES = (4, 5)
STEP = {4: 0x9C400, 5: 0x51400}  # `c[-30]`: LFO phase step per call
OFFSET = {4: 0, 5: 0x8000_0000}  # `c[-28]`: phase of the right channel
SHAPE = 0x3FC9_006A  # `c[-22]`: gain of the squared phase ahead of the clip
# `c[-26 .. -23]` of the boot script: sweep gain, sweep centre, damping slope (0), damping.
STATIC = {
    0: (0x3D03_E426, 0x3D24_3FE6, 0x0000_0000, 0x3FC0_EF35),
    4: (0x3D80_0000, 0x3D9F_F2E5, 0x0000_0000, 0x3FBE_00D2),
}
SECTIONS = 3


def depth(feedback: int) -> int:
    """`c[-27]` in 128ths at `kDlyFbkAmt` `feedback`."""
    return 70 - math.ceil(30 * feedback / 127)


def lfo(phase: int) -> float:
    """The sweep in `[-1, 1]` of a 32-bit phase: a squared ramp, clipped."""
    signed = phase - (1 << 32) if phase >> 31 else phase
    p = as_f32(signed * 2.0**-31)
    s = min(as_f32(as_f32(p * p) * word_f32(SHAPE)), 1.0)
    return as_f32(as_f32(s + s) - 1.0)


def coefficients(phase: int, feedback: int, words: tuple[int, ...]) -> tuple[float, float]:
    """`(frequency, damping)` of the three sections for one call."""
    gain, centre, slope, damping = map(word_f32, words)
    u = as_f32(lfo(phase) * as_f32(depth(feedback) / 128))
    return as_f32(centre + as_f32(u * gain)), as_f32(as_f32(slope * u) + damping)


def section(x: float, state: list[float], a: float, b: float) -> float:
    """One state variable all-pass; `state` is `[band, low]`."""
    band, low = state
    low = as_f32(low + as_f32(band * a))
    high = as_f32(as_f32(x - low) - as_f32(band * b))
    new_band = as_f32(as_f32(high * a) + band)
    state[0], state[1] = new_band, low
    return as_f32(as_f32(low + high) - as_f32(new_band * b))


def model(
    signal: list[list[float]],
    delay_type: int,
    feedback: int,
    words: tuple[int, ...],
    per_call: int = 4,
    phase: int = 0,
) -> list[list[float]]:
    """The stage on `[[left...], [right...]]` at the unit rate, `per_call` frames per call."""
    out = []
    for ch, channel in enumerate(signal):
        states = [[0.0, 0.0] for _ in range(SECTIONS)]
        at = (phase + ch * OFFSET[delay_type]) & 0xFFFF_FFFF
        ys = []
        for n, x in enumerate(channel):
            if n % per_call == 0:
                at = (at + STEP[delay_type]) & 0xFFFF_FFFF
                a, b = coefficients(at, feedback, words)
            for state in states:
                x = section(x, state, a, b)
            ys.append(x)
        out.append(ys)
    return out


def relative_rms(got: list[float], want: list[float]) -> float:
    energy = sum(w * w for w in want)
    error = sum((g - w) ** 2 for g, w in zip(got, want))
    return (error / energy) ** 0.5 if energy else 0.0


def words_report(rig, ns) -> int:  # pragma: no cover - needs the booted firmware
    state, failed = STATE[ns.unit], 0
    boot = boot_words(ns.boot_words.read_text(), state)
    static = tuple(boot.get(state + o, 0) for o in (-26, -25, -24, -23))
    failed += static != STATIC[ns.unit]
    print(f"unit {ns.unit}: boot words c[-26..-23] match: {static == STATIC[ns.unit]}")
    for delay_type in TYPES:
        e = delay_edits(rig, ns.unit, delay_type)
        e.set("kDlyMix", 64)
        bad = 0
        for fb in range(128):
            e.set("kDlyFbkAmt", fb)
            bad += word_f32(e.words.get(state - 27, 0)) != depth(fb) / 128
        step, offset = e.words.get(state - 30, 0), e.words.get(state - 28, 0)
        ok = step == STEP[delay_type] and offset == OFFSET[delay_type]
        ok = ok and e.words.get(state - 22) == SHAPE
        failed += bad + (not ok)
        print(
            f"unit {ns.unit} type {delay_type}: step 0x{step:x}, right offset 0x{offset:x}, "
            f"step / offset / shape as expected: {ok}, depth differs at {bad} of 128 values"
        )
    return failed


def compare(rig, ns) -> int:  # pragma: no cover - needs the booted firmware and the oracle
    """The routine alone on the pass input, against `model`."""
    import fx_oracle_live as live
    import numpy as np

    state = STATE[0]
    boot = boot_words(ns.boot_words.read_text(), state)
    lead, noise, total = 12_000, 6_000, 24_000
    rng = np.random.default_rng(3)
    sig = np.zeros((lead + total, 2), np.float32)
    sig[lead : lead + noise] = rng.uniform(-0.5, 0.5, (noise, 2))

    def run(delay_type: int, feedback: int, extra, record=True):
        e = delay_edits(rig, 0, delay_type)
        e.set("kDlyMix", 64)
        e.set("kDlyFbkAmt", feedback)
        words = live.null_chain() + [(live.MASTER, live.F_ONE), *sorted(boot.items())]
        words += sorted(e.words.items()) + (alone(ROUTINE, state) if record else []) + extra
        return run_oracle(ns, words, sig)[lead : lead + total]

    peaks = [
        float(np.abs(run(4, 64, extra, record=False)).max())
        for extra in ([], [(DLY_DRY, live.f32(0.0))])
    ]
    print(
        f"behind the delay record: peak {peaks[0]:.5f}, with the delay's dry gain 0 {peaks[1]:.5f}"
    )
    if peaks[1] != 0.0 or peaks[0] == 0.0:
        return 1
    x = sig[lead : lead + total]
    # Zero frequency and damping turn the sections into a wire: the gain of the harness path.
    wire = run(4, 0, [(state + o, 0) for o in (-26, -25, -24, -23)])
    gain = float(np.median(wire[:noise] / x[:noise]))
    silence = [0.0] * lead
    worst = 0.0
    for delay_type in TYPES:
        for feedback in (0, 127):
            got = run(delay_type, feedback, [])
            ys = model(
                [silence + x[:, ch].tolist() for ch in (0, 1)], delay_type, feedback, STATIC[0]
            )
            want = [v * gain for ch in (0, 1) for v in ys[ch][lead:]]
            residual = relative_rms(want, got.T.reshape(-1).tolist())
            worst = max(worst, residual)
            print(f"type {delay_type} feedback {feedback}: residual {residual:.1e} of the signal")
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
