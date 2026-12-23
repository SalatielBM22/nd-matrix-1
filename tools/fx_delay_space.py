#!/usr/bin/env python3
"""The delay feedback effect `SPACE` of the booted firmware (`kDlyFbFxType` 10 and 11).

`words` prints the context words the ARM writes for the effect record of one unit: the read
offsets of the four all-passes, their gains and the mix, and whether `kDlyFbkAmt` and `kDlyMix`
change them. `compare` runs the synth routine `0x123C0F` alone on the live oracle with noise and
compares its output with the model of `fx/fw_delay_space.rs`; it also runs it behind the delay
record, to show that it takes the delay output, dry included.

    A="target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin"
    uv run --with unicorn python -I tools/fx_delay_space.py words $A --unit 0
    uv run --with unicorn python -I tools/fx_delay_space.py compare $A

`--cache target/settled.snap` reuses the boot; `compare` reads `--image`, `--boot-words` and
`--sharc`. Unit 0 is a synth unit, unit 4 a piano unit. Output is offsets, levels and the derived
gains only (D20).
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import fx_pe
from fx_delay_rig import DLY_DRY, alone, as_f32, boot_words, delay_edits, run_oracle

# All-pass delays per channel (L, R) in synth unit frames, the gain and `(wet, dry)` per type.
DELAYS = ((456, 1112, 880, 688), (488, 1152, 856, 640))
G = 0.7
MIX = {10: (0.707, 0.707), 11: (1.0, 0.0)}
ROUTINE = 0x123C0F  # the synth unit routine
STATE = {0: 0xC2660, 4: 0xC26A8}  # state pointer of the effect record
FRAMES_PER_WORD = 2  # both units pack two frames of one channel into a line word
# A region the harness leaves alone: the boot state of the line is shared with other stages there.
LINE = 0xB9000


def delays(offsets: list[int]) -> list[int]:
    """Delays in unit frames of one channel's four all-passes from its read offsets."""
    words = [0, *offsets]
    return [(a - b) * FRAMES_PER_WORD for a, b in zip(words, words[1:])]


def stored(x: float) -> float:
    """`x` after one trip through the 16-bit line."""
    bits = struct.unpack("<I", struct.pack("<f", x))[0]
    return struct.unpack("<f", struct.pack("<I", fx_pe.funpack(fx_pe.fpack(bits))))[0]


def all_pass(signal: list[float], frames: int) -> list[float]:
    line, at, out = [0.0] * frames, 0, []
    g = as_f32(G)
    for x in signal:
        y = as_f32(line[at] + as_f32(g * x))
        line[at] = stored(as_f32(x - as_f32(g * y)))
        at = (at + 1) % frames
        out.append(y)
    return out


def model(signal: list[list[float]], delay_type: int) -> list[list[float]]:
    """The stage on `[[left...], [right...]]` at the synth unit rate."""
    wet, dry = (as_f32(v) for v in MIX[delay_type])
    out = []
    for channel, frames in zip(signal, DELAYS):
        y = channel
        for n in frames:
            y = all_pass(y, n)
        out.append([as_f32(a * wet + x * dry) for a, x in zip(y, channel)])
    return out


def relative_rms(got: list[float], want: list[float]) -> float:
    energy = sum(w * w for w in want)
    error = sum((g - w) ** 2 for g, w in zip(got, want))
    return (error / energy) ** 0.5 if energy else 0.0


def words_report(rig, unit: int) -> int:  # pragma: no cover - needs the booted firmware
    state, failed = STATE[unit], 0
    for delay_type in MIX:
        e = delay_edits(rig, unit, delay_type)

        def context() -> dict[int, int]:
            return {a - state: w for a, w in e.words.items() if -0x20 <= a - state < -0xC}

        e.set("kDlyMix", 64)
        e.set("kDlyFbkAmt", 0)
        first = context()
        for name, value in (("kDlyFbkAmt", 127), ("kDlyMix", 127)):
            e.set(name, value)
        fixed = context() == first
        signed = {o: w - (1 << 32) if w >> 31 else w for o, w in first.items()}
        floats = {o: struct.unpack("<f", struct.pack("<I", first[o]))[0] for o in range(-18, -12)}
        got = [delays([signed[-32 + ch + 2 * k] for k in range(4)]) for ch in (0, 1)]
        want = [[n // (1 if unit == 0 else 2) for n in channel] for channel in DELAYS]
        mix = (round(floats[-16], 3), round(floats[-18], 3))
        ok = got == want and mix == MIX[delay_type] and round(floats[-13], 3) == G and fixed
        failed += not ok
        print(
            f"unit {unit} type {delay_type}: delays {got}, g {floats[-13]:.3f}/{floats[-14]:.3f}, "
            f"wet/dry {mix[0]}/{mix[1]}, unchanged by feedback and mix: {fixed}"
        )
    return failed


def compare(rig, ns) -> int:  # pragma: no cover - needs the booted firmware and the oracle
    """The routine alone on the pass input, against `model`."""
    import fx_oracle_live as live
    import numpy as np

    state = STATE[0]
    boot = boot_words(ns.boot_words.read_text(), state)
    lead, noise, total = 12_000, 6_000, 30_000
    rng = np.random.default_rng(3)
    sig = np.zeros((lead + total, 2), np.float32)
    sig[lead : lead + noise] = rng.uniform(-0.5, 0.5, (noise, 2))
    out = {}
    cases = ("through", 10), (10, 10), (11, 11), ("chained", 11), ("chained, no dry", 11)
    for name, delay_type in cases:
        e = delay_edits(rig, 0, delay_type)
        e.set("kDlyMix", 64)
        words = live.null_chain() + [(live.MASTER, live.F_ONE), *sorted(boot.items())]
        words += sorted(e.words.items())
        words += [(state - 24, LINE), (state - 23, LINE)]
        if str(name).startswith("chained"):  # the delay record, then the effect
            words += [(DLY_DRY, live.f32(0.0))] if name.endswith("no dry") else []
        else:  # the effect in the first record, and nothing after it
            words += alone(ROUTINE, state)
        if name == "through":  # wet 0, dry 1: the gain of the harness path
            words += [
                (state + o, live.f32(v))
                for o, v in ((-18, 1.0), (-17, 1.0), (-16, 0.0), (-15, 0.0))
            ]
        out[name] = run_oracle(ns, words, sig)[lead : lead + total]
    peaks = [float(np.abs(out[n]).max()) for n in ("chained", "chained, no dry")]
    print(
        f"behind the delay record: peak {peaks[0]:.5f}, with the delay's dry gain 0 {peaks[1]:.5f}"
    )
    if peaks[1] != 0.0 or peaks[0] == 0.0:
        return 1
    x = sig[lead : lead + total]
    gain = float(np.median(out["through"][:noise] / x[:noise]))
    # The harness gain splits into one before the record and one after it. The split decides the
    # line's rounding, so it is fitted on the start of the first type.
    head = 2_600

    def error(pre: float, delay_type: int, frames: int) -> float:
        xs = [(x[:frames, ch] * np.float32(pre)).tolist() for ch in (0, 1)]
        ys = model(xs, delay_type)
        got = [v * as_f32(gain / pre) for ch in (0, 1) for v in ys[ch]]
        want = out[delay_type][:frames].T.reshape(-1).tolist()
        return relative_rms(got, want)

    pre = min((as_f32(1 - k * 1e-6) for k in range(-4, 25, 2)), key=lambda p: error(p, 11, head))
    worst = 0.0
    for delay_type in MIX:
        early, whole = error(pre, delay_type, head), error(pre, delay_type, total)
        worst = max(worst, whole)
        print(
            f"type {delay_type}: residual {early:.1e} of the signal over {head} frames, "
            f"{whole:.1e} over {total}"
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
    return 1 if words_report(rig, ns.unit) else 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
